//! What threads did when, for Basecamp's recap: token usage per turn as agents report it, turns
//! that failed or were stopped, and the prompts and turn ends stored in transcripts. Imported history that hasn't been continued here
//! isn't in the store; `basecamp` reads it from the agents' own files.

use super::{Store, Thread};
use crate::pricing::Spend;
use crate::types::{AgentId, TokenUsage, UsageCost};
use anyhow::Result;
use rusqlite::{OptionalExtension as _, params};
use std::collections::{HashMap, HashSet};

/// One row per model a turn used (sub-agents on another model add rows of their own), with
/// what it cost at API prices when that was known (`cost_reported`: the agent's own figure).
pub(super) const SCHEMA: &str = "CREATE TABLE IF NOT EXISTS token_usage (
  thread_id TEXT NOT NULL, at INTEGER NOT NULL, agent TEXT NOT NULL, model TEXT,
  input INTEGER NOT NULL, output INTEGER NOT NULL, cache_read INTEGER NOT NULL, cache_write INTEGER NOT NULL,
  cost_usd REAL, cost_reported INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS token_usage_at ON token_usage(at);
CREATE INDEX IF NOT EXISTS token_usage_thread ON token_usage(thread_id);
CREATE TABLE IF NOT EXISTS turn_stops (
  thread_id TEXT NOT NULL, at INTEGER NOT NULL, took_secs INTEGER NOT NULL, failed INTEGER NOT NULL,
  reason TEXT
);
CREATE INDEX IF NOT EXISTS turn_stops_at ON turn_stops(at);
CREATE INDEX IF NOT EXISTS turn_stops_thread ON turn_stops(thread_id);
CREATE TABLE IF NOT EXISTS history_cache (key TEXT PRIMARY KEY, stamp TEXT NOT NULL, data TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS waits (
  thread_id TEXT NOT NULL, asked_at INTEGER NOT NULL, answered_at INTEGER NOT NULL, kind TEXT NOT NULL, outcome TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS waits_thread ON waits(thread_id);";

/// Columns `token_usage` gained after it was first made.
const COLUMNS_ADDED: &[(&str, &str)] = &[
    ("cost_usd", "REAL"),
    ("cost_reported", "INTEGER NOT NULL DEFAULT 0"),
];

/// Make the tables, and add the columns they gained since. True when `turn_stops` has just
/// gained `reason`: the stops recorded before it get theirs from their transcripts
/// (`backfill_stop_reasons`), once the transcripts' table is current.
pub(super) fn migrate(conn: &rusqlite::Connection) -> rusqlite::Result<bool> {
    conn.execute_batch(SCHEMA)?;
    let stops: HashSet<String> = conn
        .prepare("SELECT name FROM pragma_table_info('turn_stops')")?
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let reasons_added = !stops.contains("reason");
    if reasons_added {
        conn.execute("ALTER TABLE turn_stops ADD COLUMN reason TEXT", [])?;
    }
    let have: HashSet<String> = conn
        .prepare("SELECT name FROM pragma_table_info('token_usage')")?
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    for (name, decl) in COLUMNS_ADDED {
        if !have.contains(*name) {
            conn.execute(
                &format!("ALTER TABLE token_usage ADD COLUMN {name} {decl}"),
                [],
            )?;
        }
    }
    Ok(reasons_added)
}

/// How far from a stop its transcript's error is looked for, either way (ms).
const REASON_NEAR_MS: i64 = 10 * 60_000;

/// Failed stops recorded before `turn_stops` kept a reason: the error (or notice) their
/// transcript has nearest the stop, within ten minutes. Once, as the column is added.
pub(super) fn backfill_stop_reasons(conn: &rusqlite::Connection) -> rusqlite::Result<()> {
    conn.execute(
        "UPDATE turn_stops SET reason = (
           SELECT json_extract(i.data, '$.text') FROM items i
           WHERE i.thread_id = turn_stops.thread_id
             AND i.created_at BETWEEN turn_stops.at - ?1 AND turn_stops.at + ?1
             AND json_extract(i.data, '$.kind') IN ('error', 'notice')
           ORDER BY abs(i.created_at - turn_stops.at) LIMIT 1
         ) WHERE failed = 1 AND reason IS NULL",
        [REASON_NEAR_MS],
    )?;
    Ok(())
}

/// Whether a stop recorded as failed really was: one the user stopped (as an old Trek could
/// record it) wasn't.
fn really_failed(failed: bool, reason: Option<&str>) -> bool {
    failed
        && reason.is_none_or(|r| crate::recover::classify(r) != crate::recover::Failure::UserStop)
}

/// A turn that failed, and why (`None`: no reason was recorded or found).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FailedTurn {
    pub thread_id: String,
    pub at: i64,
    pub reason: Option<String>,
}

/// Tokens one model used in one turn of a thread.
#[derive(Debug, Clone, PartialEq)]
pub struct UsageRow {
    pub thread_id: String,
    /// When the agent reported it (unix ms): the end of the turn.
    pub at: i64,
    pub agent: AgentId,
    pub model: Option<String>,
    pub tokens: TokenUsage,
    /// What it cost at API prices, as recorded (`None`: no price was known then).
    pub cost: Option<UsageCost>,
}

impl UsageRow {
    /// Spend of `rows`, priced from the table where no cost was recorded.
    pub fn spend<'a>(rows: impl IntoIterator<Item = &'a UsageRow>) -> Spend {
        let mut s = Spend::default();
        for r in rows {
            s.add(&r.agent, r.model.as_deref(), &r.tokens, r.cost, r.at);
        }
        s
    }
}

const ROW_COLS: &str =
    "thread_id, at, agent, model, input, output, cache_read, cache_write, cost_usd, cost_reported";

fn row(r: &rusqlite::Row) -> rusqlite::Result<UsageRow> {
    Ok(UsageRow {
        thread_id: r.get(0)?,
        at: r.get(1)?,
        agent: AgentId::from_key(&r.get::<_, String>(2)?),
        model: r.get(3)?,
        tokens: TokenUsage {
            input: r.get::<_, i64>(4)?.max(0) as u64,
            output: r.get::<_, i64>(5)?.max(0) as u64,
            cache_read: r.get::<_, i64>(6)?.max(0) as u64,
            cache_write: r.get::<_, i64>(7)?.max(0) as u64,
        },
        cost: r.get::<_, Option<f64>>(8)?.map(|usd| UsageCost {
            usd,
            reported: r.get::<_, bool>(9).unwrap_or(false),
        }),
    })
}

/// A transcript entry that tells when work happened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Activity {
    /// The user sent a message (asides, like `/model` or a typed answer, aren't prompts).
    Prompt { at: i64 },
    /// A turn finished cleanly after `took_secs`.
    TurnEnd { at: i64, took_secs: u32 },
    /// A turn failed, or was stopped, after `took_secs`. Transcripts don't keep these as turn
    /// ends; Trek records them apart.
    TurnStopped {
        at: i64,
        took_secs: u32,
        failed: bool,
    },
}

impl Activity {
    pub fn at(&self) -> i64 {
        match self {
            Activity::Prompt { at }
            | Activity::TurnEnd { at, .. }
            | Activity::TurnStopped { at, .. } => *at,
        }
    }
}

/// What a thread asked of the user and how long it waited for the answer: an approval, a
/// question, a plan or a secret, from the moment it was asked to the moment it was answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wait {
    pub asked_at: i64,
    pub answered_at: i64,
    pub kind: WaitKind,
    pub outcome: WaitOutcome,
}

impl Wait {
    pub fn waited_ms(&self) -> i64 {
        (self.answered_at - self.asked_at).max(0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WaitKind {
    Approval,
    Question,
    Plan,
    Secret,
}

impl WaitKind {
    pub fn key(self) -> &'static str {
        match self {
            WaitKind::Approval => "approval",
            WaitKind::Question => "question",
            WaitKind::Plan => "plan",
            WaitKind::Secret => "secret",
        }
    }

    fn from_key(s: &str) -> WaitKind {
        match s {
            "question" => WaitKind::Question,
            "plan" => WaitKind::Plan,
            "secret" => WaitKind::Secret,
            _ => WaitKind::Approval,
        }
    }
}

/// How the user answered: allowed (once or for the session), denied, or answered (a question,
/// a plan, a secret).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WaitOutcome {
    Allowed,
    Denied,
    Answered,
}

impl WaitOutcome {
    pub fn key(self) -> &'static str {
        match self {
            WaitOutcome::Allowed => "allowed",
            WaitOutcome::Denied => "denied",
            WaitOutcome::Answered => "answered",
        }
    }

    fn from_key(s: &str) -> WaitOutcome {
        match s {
            "allowed" => WaitOutcome::Allowed,
            "denied" => WaitOutcome::Denied,
            _ => WaitOutcome::Answered,
        }
    }
}

/// A tool call in a stored transcript, for Basecamp: when it ran (its turn's prompt, else when
/// it was saved), what kind of call its title says it is, how it ended, and the lines it changed.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolEvent {
    pub at: i64,
    pub kind: ToolKind,
    pub status: super::ToolStatus,
    /// Lines added and removed, where Trek counted them.
    pub lines: Option<(u32, u32)>,
    /// An edit's file (a hash of the first line of its detail), for counting files changed.
    pub file: Option<u64>,
    /// A pull request card's state (`trek-pr:` rows): opened at `created_ms`, merged when its
    /// phase says so (at `phase_at_ms`).
    pub pr: Option<PrEvent>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrEvent {
    pub url: String,
    pub opened_at: i64,
    pub merged_at: Option<i64>,
}

/// A tool call's kind, from the title agents give its row ("Run command", "Read", "Edit"): the
/// app's `activity::tool_kind` reads them the same way.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ToolKind {
    Command,
    Edit,
    Read,
    Search,
    Web,
    Agent,
    PullRequest,
    Other,
}

impl ToolKind {
    pub const ALL: [ToolKind; 8] = [
        ToolKind::Command,
        ToolKind::Edit,
        ToolKind::Read,
        ToolKind::Search,
        ToolKind::Web,
        ToolKind::Agent,
        ToolKind::PullRequest,
        ToolKind::Other,
    ];

    pub fn of(id: &str, title: &str) -> ToolKind {
        if id.starts_with(PR_ROW) {
            return ToolKind::PullRequest;
        }
        match title {
            "Subagent" => ToolKind::Agent,
            "Fetch" => ToolKind::Web,
            t if t.starts_with("Search the web") || t.starts_with("Web") => ToolKind::Web,
            t if t.starts_with("Run") || t.starts_with("Ran") => ToolKind::Command,
            t if t.starts_with("Edit") || t.starts_with("Wr") => ToolKind::Edit,
            t if t.starts_with("Read") => ToolKind::Read,
            t if t.contains("Search") || t.starts_with("List") => ToolKind::Search,
            _ => ToolKind::Other,
        }
    }

    /// "Commands", "Edits", …
    pub fn label(self) -> &'static str {
        match self {
            ToolKind::Command => "Commands",
            ToolKind::Edit => "Edits",
            ToolKind::Read => "Reads",
            ToolKind::Search => "Searches",
            ToolKind::Web => "Web",
            ToolKind::Agent => "Sub-agents",
            ToolKind::PullRequest => "Pull requests",
            ToolKind::Other => "Other tools",
        }
    }
}

/// The row id prefix of pull request cards (`pr_card` in the app).
pub const PR_ROW: &str = "trek-pr:";

impl Store {
    /// The user answered what `thread_id` asked at `asked_at`.
    pub fn record_wait(
        &self,
        thread_id: &str,
        asked_at: i64,
        answered_at: i64,
        kind: WaitKind,
        outcome: WaitOutcome,
    ) -> Result<()> {
        self.with(|c| {
            c.prepare_cached(
                "INSERT INTO waits (thread_id, asked_at, answered_at, kind, outcome) VALUES (?1, ?2, ?3, ?4, ?5)",
            )?
            .execute(params![thread_id, asked_at, answered_at, kind.key(), outcome.key()])?;
            Ok(())
        })
    }

    /// Every wait of `threads` (all of them with `None`), by thread, oldest first.
    pub fn waits_of(&self, threads: Option<&[String]>) -> Result<Vec<(String, Wait)>> {
        fn wait(r: &rusqlite::Row) -> rusqlite::Result<(String, Wait)> {
            Ok((
                r.get(0)?,
                Wait {
                    asked_at: r.get(1)?,
                    answered_at: r.get(2)?,
                    kind: WaitKind::from_key(&r.get::<_, String>(3)?),
                    outcome: WaitOutcome::from_key(&r.get::<_, String>(4)?),
                },
            ))
        }
        self.reading(|c| {
            let cols = "thread_id, asked_at, answered_at, kind, outcome";
            let mut out = vec![];
            match threads {
                None => {
                    let mut st =
                        c.prepare(&format!("SELECT {cols} FROM waits ORDER BY answered_at"))?;
                    for r in st.query_map([], wait)? {
                        out.push(r?);
                    }
                }
                Some(ids) => {
                    let mut st = c.prepare_cached(&format!(
                        "SELECT {cols} FROM waits WHERE thread_id = ?1 ORDER BY answered_at"
                    ))?;
                    for id in ids {
                        for r in st.query_map([id], wait)? {
                            out.push(r?);
                        }
                    }
                }
            }
            Ok(out)
        })
    }

    /// How many waits each thread has recorded: with `usage_counts`, what says a thread's numbers moved.
    pub fn wait_counts(&self) -> Result<HashMap<String, usize>> {
        self.reading(|c| {
            let mut st =
                c.prepare_cached("SELECT thread_id, COUNT(*) FROM waits GROUP BY thread_id")?;
            let rows = st.query_map([], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)? as usize))
            })?;
            rows.collect()
        })
    }

    /// The tool calls in the stored transcripts of `threads` (all threads active since `since`
    /// with `None`), by thread in transcript order. Each is dated by the prompt that started its
    /// turn (else by when it was saved). Rows are told apart by the start of their JSON, and a
    /// tool row is never parsed whole: its id, title and the start of its detail come first in
    /// it and its status last (serde writes the fields in order), and its output, most of a long
    /// history, sits between. Only a pull request card's detail is read whole.
    pub fn tool_events(
        &self,
        threads: Option<&[String]>,
        since: i64,
    ) -> Result<Vec<(String, ToolEvent)>> {
        let sql = |filter: &str| {
            format!(
                "SELECT i.thread_id, substr(i.data, 1, 14) = '{{\"kind\":\"user\"',
                        CASE WHEN substr(i.data, 1, 14) = '{{\"kind\":\"user\"' THEN json_extract(i.data, '$.at') END,
                        i.created_at, substr(i.data, 1, {HEAD}), substr(i.data, -{TAIL}),
                        CASE WHEN substr(i.data, 1, 29) = '{{\"kind\":\"tool\",\"id\":\"{PR_ROW}' THEN json_extract(i.data, '$.detail') END
                 FROM items i JOIN threads t ON t.id = i.thread_id
                 WHERE {filter}
                   AND (substr(i.data, 1, 14) = '{{\"kind\":\"tool\"'
                        OR (substr(i.data, 1, 14) = '{{\"kind\":\"user\"' AND COALESCE(json_extract(i.data, '$.aside'), 0) = 0))
                 ORDER BY i.thread_id, i.seq"
            )
        };
        self.reading(|c| {
            let mut out = vec![];
            let mut walk = |rows: &mut rusqlite::Rows,
                            lines: &HashMap<(String, String), (u32, u32)>|
             -> rusqlite::Result<()> {
                let mut current: Option<String> = None;
                let mut turn_at: Option<i64> = None;
                while let Some(r) = rows.next()? {
                    let thread: String = r.get(0)?;
                    if current.as_deref() != Some(&thread) {
                        current = Some(thread.clone());
                        turn_at = None;
                    }
                    if r.get::<_, bool>(1)? {
                        if let Some(at) = r.get::<_, Option<i64>>(2)? {
                            turn_at = Some(at);
                        }
                        continue;
                    }
                    let saved: i64 = r.get(3)?;
                    let head: String = r.get(4)?;
                    let tail: String = r.get(5)?;
                    let id = json_field(&head, "id").unwrap_or_default();
                    let title = json_field(&head, "title").unwrap_or_default();
                    let status = match json_field(&tail, "status").as_deref() {
                        Some("failed") => super::ToolStatus::Failed,
                        Some("denied") => super::ToolStatus::Denied,
                        Some("interrupted") => super::ToolStatus::Interrupted,
                        Some("running") => super::ToolStatus::Running,
                        _ => super::ToolStatus::Done,
                    };
                    let kind = ToolKind::of(&id, &title);
                    let pr = (kind == ToolKind::PullRequest)
                        .then(|| r.get::<_, Option<String>>(6).ok().flatten())
                        .flatten()
                        .and_then(|d| pr_event(&d));
                    let file = (kind == ToolKind::Edit)
                        .then(|| json_field(&head, "detail"))
                        .flatten()
                        .and_then(|d| {
                            let first = d.lines().next()?.trim().to_string();
                            (!first.is_empty()).then(|| {
                                use std::hash::{Hash as _, Hasher as _};
                                let mut h = std::collections::hash_map::DefaultHasher::new();
                                first.hash(&mut h);
                                h.finish()
                            })
                        });
                    let lines = lines.get(&(thread.clone(), id)).copied();
                    out.push((
                        thread,
                        ToolEvent {
                            at: turn_at.unwrap_or(saved),
                            kind,
                            status,
                            lines,
                            file,
                            pr,
                        },
                    ));
                }
                Ok(())
            };
            let line_row = |r: &rusqlite::Row| -> rusqlite::Result<((String, String), (u32, u32))> {
                Ok(((r.get(0)?, r.get(1)?), (r.get(2)?, r.get(3)?)))
            };
            match threads {
                None => {
                    let lines: HashMap<(String, String), (u32, u32)> = c
                        .prepare("SELECT thread_id, tool_id, added, removed FROM tool_lines")?
                        .query_map([], line_row)?
                        .collect::<rusqlite::Result<_>>()?;
                    let mut st = c.prepare(&sql("t.updated_at >= ?1"))?;
                    walk(&mut st.query([since])?, &lines)?;
                }
                Some(ids) => {
                    let mut st = c.prepare_cached(&sql("i.thread_id = ?1"))?;
                    let mut lines_of = c.prepare_cached(
                        "SELECT thread_id, tool_id, added, removed FROM tool_lines WHERE thread_id = ?1",
                    )?;
                    for id in ids {
                        let lines: HashMap<(String, String), (u32, u32)> = lines_of
                            .query_map([id], line_row)?
                            .collect::<rusqlite::Result<_>>()?;
                        walk(&mut st.query([id])?, &lines)?;
                    }
                }
            }
            Ok(out)
        })
    }

    /// Keep what one model used in a turn of `thread_id`, and what it cost if that's known. A
    /// report with neither tokens nor a cost isn't kept.
    pub fn record_usage(
        &self,
        thread_id: &str,
        at: i64,
        agent: &AgentId,
        model: Option<&str>,
        tokens: &TokenUsage,
        cost: Option<UsageCost>,
    ) -> Result<()> {
        if tokens.is_empty() && cost.is_none_or(|c| c.usd <= 0.0) {
            return Ok(());
        }
        self.with(|c| {
            c.prepare_cached(
                "INSERT INTO token_usage (thread_id, at, agent, model, input, output, cache_read, cache_write, cost_usd, cost_reported) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            )?
            .execute(params![
                thread_id,
                at,
                agent.key(),
                model,
                tokens.input as i64,
                tokens.output as i64,
                tokens.cache_read as i64,
                tokens.cache_write as i64,
                cost.map(|c| c.usd),
                cost.is_some_and(|c| c.reported)
            ])?;
            Ok(())
        })
    }

    /// Everything `threads` reported, oldest first.
    pub fn usage_of(&self, threads: &[String]) -> Result<Vec<UsageRow>> {
        self.reading(|c| {
            let mut st = c.prepare_cached(&format!(
                "SELECT {ROW_COLS} FROM token_usage WHERE thread_id = ?1 ORDER BY at"
            ))?;
            let mut out = Vec::new();
            for id in threads {
                for r in st.query_map([id], row)? {
                    out.push(r?);
                }
            }
            out.sort_by_key(|r| r.at);
            Ok(out)
        })
    }

    /// The sub-agents `id` started, theirs, and so on down.
    pub fn descendants(&self, id: &str) -> Result<Vec<String>> {
        self.reading(|c| {
            let mut st = c.prepare_cached(
                "WITH RECURSIVE sub(id) AS (
                   SELECT id FROM threads WHERE parent_id = ?1
                   UNION SELECT t.id FROM threads t JOIN sub ON t.parent_id = sub.id
                 ) SELECT id FROM sub",
            )?;
            let rows = st.query_map([id], |r| r.get(0))?;
            rows.collect()
        })
    }

    /// A turn of `thread_id` that failed (or was stopped, `failed` false) at `at`.
    pub fn record_stop(
        &self,
        thread_id: &str,
        at: i64,
        took_secs: u32,
        failed: bool,
    ) -> Result<()> {
        self.record_stop_why(thread_id, at, took_secs, failed, None)
    }

    /// `record_stop`, with what the turn ended on (its error, or "Interrupted"). A failure
    /// that was the user stopping it is recorded as a stop.
    pub fn record_stop_why(
        &self,
        thread_id: &str,
        at: i64,
        took_secs: u32,
        failed: bool,
        reason: Option<&str>,
    ) -> Result<()> {
        let failed = really_failed(failed, reason);
        self.with(|c| {
            c.prepare_cached(
                "INSERT INTO turn_stops (thread_id, at, took_secs, failed, reason) VALUES (?1, ?2, ?3, ?4, ?5)",
            )?
            .execute(params![thread_id, at, took_secs, failed, reason])?;
            Ok(())
        })
    }

    /// Recovery from a passing failure gave up on `thread_id`'s turn (`crate::recover`): its
    /// latest stop, recorded as a stop while Trek tried again, failed after all.
    pub fn fail_last_stop(&self, thread_id: &str, reason: &str) -> Result<()> {
        self.with(|c| {
            c.prepare_cached(
                "UPDATE turn_stops SET failed = 1, reason = ?2 WHERE rowid = (
                   SELECT rowid FROM turn_stops WHERE thread_id = ?1 ORDER BY at DESC LIMIT 1)",
            )?
            .execute(params![thread_id, reason])?;
            Ok(())
        })
    }

    /// Turns that failed in `[from, to)`, latest first, with why.
    pub fn failed_turns(&self, from: i64, to: i64) -> Result<Vec<FailedTurn>> {
        self.reading(|c| {
            let mut st = c.prepare_cached(
                "SELECT thread_id, at, reason FROM turn_stops
                 WHERE failed = 1 AND at >= ?1 AND at < ?2 ORDER BY at DESC",
            )?;
            let rows = st.query_map(params![from, to], |r| {
                Ok(FailedTurn {
                    thread_id: r.get(0)?,
                    at: r.get(1)?,
                    reason: r.get(2)?,
                })
            })?;
            let rows: Vec<FailedTurn> = rows.collect::<rusqlite::Result<_>>()?;
            Ok(rows
                .into_iter()
                .filter(|f| really_failed(true, f.reason.as_deref()))
                .collect())
        })
    }

    /// When Trek first recorded usage for each of `threads` (those it has recorded any for).
    pub fn first_usage(&self, threads: &[String]) -> Result<HashMap<String, i64>> {
        self.reading(|c| {
            let mut st =
                c.prepare_cached("SELECT MIN(at) FROM token_usage WHERE thread_id = ?1")?;
            let mut out = HashMap::new();
            for id in threads {
                if let Some(at) = st.query_row([id], |r| r.get::<_, Option<i64>>(0))? {
                    out.insert(id.clone(), at);
                }
            }
            Ok(out)
        })
    }

    /// Usage reported in `[from, to)`, oldest first.
    pub fn usage_between(&self, from: i64, to: i64) -> Result<Vec<UsageRow>> {
        self.reading(|c| {
            let mut st = c.prepare(&format!(
                "SELECT {ROW_COLS} FROM token_usage WHERE at >= ?1 AND at < ?2 ORDER BY at"
            ))?;
            let rows = st.query_map(params![from, to], row)?;
            rows.collect()
        })
    }

    /// Threads that may have done something since `from`: active since then, and not archived
    /// by an import (a helper session, or one whose history is gone). Threads the user archived
    /// still count; the work happened.
    pub fn threads_since(&self, from: i64) -> Result<Vec<Thread>> {
        self.reading(|c| {
            let mut st = c.prepare(&format!(
                "SELECT {} FROM threads WHERE updated_at >= ?1 AND import_hidden IS NULL ORDER BY updated_at DESC",
                Self::THREAD_COLS
            ))?;
            let rows = st.query_map([from], Self::row_to_thread)?;
            rows.collect()
        })
    }

    /// Of `threads`, the ones with a stored transcript (Trek's own, or imported ones continued here).
    pub fn with_transcripts(&self, threads: &[String]) -> Result<HashSet<String>> {
        self.reading(|c| {
            let mut st =
                c.prepare_cached("SELECT EXISTS (SELECT 1 FROM items WHERE thread_id = ?1)")?;
            let mut out = HashSet::new();
            for id in threads {
                if st.query_row([id], |r| r.get::<_, bool>(0))? {
                    out.insert(id.clone());
                }
            }
            Ok(out)
        })
    }

    /// Prompts, turn ends and stopped turns with a time in `[from, to)`, by thread: transcript
    /// entries in transcript order, then the stops. Only threads active since `from` are looked
    /// through. The "Continue" a resume at a limit's reset sends on its own isn't the user's, nor
    /// is a sub-agent's brief or the message Trek wakes an agent with when its sub-agents report.
    pub fn activity_between(&self, from: i64, to: i64) -> Result<Vec<(String, Activity)>> {
        self.reading(|c| {
            let mut st = c.prepare(&activity_sql("t.updated_at >= ?1"))?;
            let rows = st.query_map(activity_params(from, to), activity_row)?;
            let mut out: Vec<(String, Activity)> = rows.collect::<rusqlite::Result<_>>()?;
            let mut st = c.prepare("SELECT thread_id, at, took_secs, failed, reason FROM turn_stops WHERE at >= ?1 AND at < ?2 ORDER BY at")?;
            for stop in st.query_map(params![from, to], stop_row)? {
                out.push(stop?);
            }
            Ok(out)
        })
    }

    /// `activity_between` all time, of `threads` only: what Basecamp reads again of the threads
    /// that moved on since it last looked.
    pub fn activity_of(&self, threads: &[String]) -> Result<Vec<(String, Activity)>> {
        self.reading(|c| {
            let mut items = c.prepare_cached(&activity_sql("i.thread_id = ?6"))?;
            let mut stops = c.prepare_cached("SELECT thread_id, at, took_secs, failed, reason FROM turn_stops WHERE thread_id = ?1 ORDER BY at")?;
            let mut out = vec![];
            for id in threads {
                let (a, b, c, d, e) = activity_params(i64::MIN, i64::MAX);
                for r in items.query_map(params![a, b, c, d, e, id], activity_row)? {
                    out.push(r?);
                }
                for r in stops.query_map([id], stop_row)? {
                    out.push(r?);
                }
            }
            Ok(out)
        })
    }

    /// For each thread with usage recorded: how many reports, and the first and last one's time.
    /// With `turns_stopped`, what tells Basecamp a thread's numbers moved without reading them.
    pub fn usage_counts(&self) -> Result<HashMap<String, (usize, i64, i64)>> {
        self.reading(|c| {
            let mut st = c.prepare_cached(
                "SELECT thread_id, COUNT(*), MIN(at), MAX(at) FROM token_usage GROUP BY thread_id",
            )?;
            let rows = st.query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    (r.get::<_, i64>(1)? as usize, r.get(2)?, r.get(3)?),
                ))
            })?;
            rows.collect()
        })
    }

    /// How many turns of each thread failed or were stopped.
    pub fn turns_stopped(&self) -> Result<HashMap<String, usize>> {
        self.reading(|c| {
            let mut st =
                c.prepare_cached("SELECT thread_id, COUNT(*) FROM turn_stops GROUP BY thread_id")?;
            let rows = st.query_map([], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)? as usize))
            })?;
            rows.collect()
        })
    }

    /// Tokens reported since `from`, summed by agent and model (and whether a cost was recorded,
    /// and the agent's own): one row each, dated at the first report. For the Usage card.
    pub fn usage_since_by_agent(&self, from: i64) -> Result<Vec<UsageRow>> {
        self.reading(|c| {
            let mut st = c.prepare_cached(
                "SELECT '', MIN(at), agent, model, SUM(input), SUM(output), SUM(cache_read), SUM(cache_write),
                        CASE WHEN COUNT(cost_usd) > 0 THEN SUM(cost_usd) END, cost_reported
                 FROM token_usage WHERE at >= ?1 GROUP BY agent, model, cost_usd IS NULL, cost_reported",
            )?;
            let rows = st.query_map([from], row)?;
            rows.collect()
        })
    }

    /// What Basecamp kept of imported histories, by key: when it read each (`stamp`) and what it
    /// found (`data`). Only `keys` are read.
    pub fn histories_kept(&self, keys: &[String]) -> Result<HashMap<String, (String, String)>> {
        self.reading(|c| {
            let mut st =
                c.prepare_cached("SELECT stamp, data FROM history_cache WHERE key = ?1")?;
            let mut out = HashMap::new();
            for key in keys {
                if let Some(found) = st
                    .query_row([key], |r| {
                        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
                    })
                    .optional()?
                {
                    out.insert(key.clone(), found);
                }
            }
            Ok(out)
        })
    }

    /// Keep what Basecamp read of imported histories, `(key, stamp, data)`, replacing what was
    /// kept under those keys. A few at a time, so the main thread's saves never wait long.
    pub fn keep_histories(&self, found: &[(String, String, String)]) -> Result<()> {
        for chunk in found.chunks(64) {
            self.with(|c| {
                let tx = c.unchecked_transaction()?;
                {
                    let mut st = tx.prepare_cached("INSERT OR REPLACE INTO history_cache (key, stamp, data) VALUES (?1, ?2, ?3)")?;
                    for (key, stamp, data) in chunk {
                        st.execute(params![key, stamp, data])?;
                    }
                }
                tx.commit()
            })?;
        }
        Ok(())
    }
}

/// How much of a tool row is read from its start (its id, title and the start of its detail) and
/// from its end (its status).
const HEAD: usize = 512;
const TAIL: usize = 32;

/// The string field `key` in the JSON object `text` starts (or ends) with, as serde writes it
/// (no spaces): `None` when it isn't there whole.
fn json_field(text: &str, key: &str) -> Option<String> {
    let pat = format!("\"{key}\":\"");
    let start = text.find(&pat)? + pat.len();
    let rest = &text[start..];
    let mut escaped = false;
    for (i, ch) in rest.char_indices() {
        match ch {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            '"' => return serde_json::from_str(&text[start - 1..start + i + 1]).ok(),
            _ => {}
        }
    }
    // Cut off by the head: what there is of it, for a detail's first line.
    let cut: String = rest.chars().take_while(|c| *c != '\\').collect();
    (key == "detail").then_some(cut)
}

/// A pull request card's detail (the app's `pr_card::Card` as JSON): only a pull request's,
/// not a release's or a workflow run's.
fn pr_event(detail: &str) -> Option<PrEvent> {
    #[derive(serde::Deserialize)]
    struct Card {
        #[serde(default)]
        kind: String,
        #[serde(default)]
        url: Option<String>,
        #[serde(default)]
        number: Option<u64>,
        #[serde(default)]
        phase: String,
        #[serde(default)]
        created_ms: i64,
        #[serde(default)]
        phase_at_ms: i64,
    }
    let card: Card = serde_json::from_str(detail).ok()?;
    if !(card.kind.is_empty() || card.kind == "pr") || card.phase == "creating" {
        return None;
    }
    let url = card.url.or_else(|| card.number.map(|n| format!("#{n}")))?;
    Some(PrEvent {
        url,
        opened_at: card.created_ms,
        merged_at: (card.phase == "merged").then_some(card.phase_at_ms.max(card.created_ms)),
    })
}

/// The transcript entries `activity_between` and `activity_of` read, of the threads `filter`
/// picks. Rows are told apart by the start of their JSON (serde writes the tag first) before
/// any is parsed: a long history is mostly tool output, which needn't be.
fn activity_sql(filter: &str) -> String {
    format!(
        "SELECT i.thread_id, json_extract(i.data, '$.kind'), json_extract(i.data, '$.at'), json_extract(i.data, '$.took_secs')
         FROM items i JOIN threads t ON t.id = i.thread_id
         WHERE {filter}
           AND (substr(i.data, 1, 14) = '{{\"kind\":\"user\"' OR substr(i.data, 1, 18) = '{{\"kind\":\"turn_end\"')
           AND json_extract(i.data, '$.kind') IN ('user', 'turn_end')
           AND COALESCE(json_extract(i.data, '$.aside'), 0) = 0
           AND NOT (json_extract(i.data, '$.kind') = 'user' AND json_extract(i.data, '$.text') IS ?3)
           AND NOT (json_extract(i.data, '$.kind') = 'user' AND (t.parent_id IS NOT NULL OR substr(json_extract(i.data, '$.text'), 1, ?4) = ?5))
           AND json_extract(i.data, '$.at') >= ?1 AND json_extract(i.data, '$.at') < ?2
         ORDER BY i.thread_id, i.seq"
    )
}

fn activity_params(from: i64, to: i64) -> (i64, i64, &'static str, i64, &'static str) {
    (
        from,
        to,
        crate::limit::CONTINUE,
        crate::orchestrate::WAKE_PREFIX.chars().count() as i64,
        crate::orchestrate::WAKE_PREFIX,
    )
}

fn activity_row(r: &rusqlite::Row) -> rusqlite::Result<(String, Activity)> {
    let kind: String = r.get(1)?;
    let at: i64 = r.get(2)?;
    let activity = match kind.as_str() {
        "user" => Activity::Prompt { at },
        _ => Activity::TurnEnd {
            at,
            took_secs: r
                .get::<_, Option<i64>>(3)?
                .unwrap_or(0)
                .clamp(0, u32::MAX as i64) as u32,
        },
    };
    Ok((r.get::<_, String>(0)?, activity))
}

fn stop_row(r: &rusqlite::Row) -> rusqlite::Result<(String, Activity)> {
    let took_secs = r.get::<_, i64>(2)?.clamp(0, u32::MAX as i64) as u32;
    Ok((
        r.get::<_, String>(0)?,
        Activity::TurnStopped {
            at: r.get(1)?,
            took_secs,
            failed: really_failed(r.get(3)?, r.get::<_, Option<String>>(4)?.as_deref()),
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Item;
    use crate::types::{Effort, HandHolding};

    fn user(text: &str, at: i64, aside: bool) -> Item {
        Item::User {
            text: text.into(),
            images: vec![],
            at: Some(at),
            resume: None,
            aside,
        }
    }

    #[test]
    fn usage_is_kept_per_turn_and_read_back_by_time() {
        let s = Store::in_memory().unwrap();
        let t = s
            .create_thread(
                None,
                AgentId::ClaudeCode,
                None,
                Effort::High,
                HandHolding::Auto,
            )
            .unwrap();
        let tokens = TokenUsage {
            input: 10,
            output: 40,
            cache_read: 22_000,
            cache_write: 1_000,
        };
        s.record_usage(
            &t.id,
            1_000,
            &AgentId::ClaudeCode,
            Some("claude-opus-5-5"),
            &tokens,
            Some(UsageCost::reported(0.0161)),
        )
        .unwrap();
        s.record_usage(
            &t.id,
            2_000,
            &AgentId::ClaudeCode,
            None,
            &TokenUsage {
                output: 5,
                ..Default::default()
            },
            None,
        )
        .unwrap();
        // Nothing used, nothing kept.
        s.record_usage(
            &t.id,
            3_000,
            &AgentId::ClaudeCode,
            None,
            &TokenUsage::default(),
            None,
        )
        .unwrap();
        let rows = s.usage_between(0, 10_000).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(
            rows[0],
            UsageRow {
                thread_id: t.id.clone(),
                at: 1_000,
                agent: AgentId::ClaudeCode,
                model: Some("claude-opus-5-5".into()),
                tokens,
                cost: Some(UsageCost::reported(0.0161))
            }
        );
        assert_eq!(rows[1].cost, None);
        assert_eq!(s.usage_between(1_500, 10_000).unwrap().len(), 1);
        assert_eq!(
            s.first_usage(&[t.id.clone(), "other".into()]).unwrap(),
            HashMap::from([(t.id.clone(), 1_000)])
        );
        // A deleted thread's usage goes with it.
        s.delete_thread(&t.id).unwrap();
        assert!(s.usage_between(0, 10_000).unwrap().is_empty());
    }

    #[test]
    fn cost_is_kept_with_the_tokens_and_survives_reopening() {
        let path =
            std::env::temp_dir().join(format!("trek-usage-cost-{}.sqlite", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let (parent, child, grandchild);
        {
            let s = Store::open(&path).unwrap();
            parent = s
                .create_thread(
                    None,
                    AgentId::ClaudeCode,
                    None,
                    Effort::High,
                    HandHolding::Auto,
                )
                .unwrap()
                .id;
            let mut c = s
                .create_thread(None, AgentId::Codex, None, Effort::Low, HandHolding::Auto)
                .unwrap();
            c.parent_id = Some(parent.clone());
            s.save_thread(&c).unwrap();
            child = c.id;
            let mut g = s
                .create_thread(None, AgentId::Codex, None, Effort::Low, HandHolding::Auto)
                .unwrap();
            g.parent_id = Some(child.clone());
            s.save_thread(&g).unwrap();
            grandchild = g.id;
            let t = TokenUsage {
                input: 1_000,
                output: 100,
                cache_read: 0,
                cache_write: 0,
            };
            s.record_usage(
                &parent,
                1,
                &AgentId::ClaudeCode,
                Some("claude-sonnet-5-5"),
                &t,
                Some(UsageCost::reported(0.25)),
            )
            .unwrap();
            s.record_usage(
                &child,
                2,
                &AgentId::Codex,
                Some("gpt-5.6-luna"),
                &t,
                Some(UsageCost::priced(0.00032)),
            )
            .unwrap();
            s.record_usage(
                &grandchild,
                3,
                &AgentId::Codex,
                Some("unknown-model"),
                &t,
                None,
            )
            .unwrap();
            // A cost with no tokens (an agent that reports only what it spent) is kept.
            s.record_usage(
                &parent,
                4,
                &AgentId::OpenCode,
                Some("anthropic/claude-sonnet-5-5"),
                &TokenUsage::default(),
                Some(UsageCost::reported(0.1)),
            )
            .unwrap();
        }
        let s = Store::open(&path).unwrap();
        let own = UsageRow::spend(&s.usage_of(std::slice::from_ref(&parent)).unwrap());
        assert!((own.usd() - 0.35).abs() < 1e-9);
        let subs = s.descendants(&parent).unwrap();
        assert_eq!(subs.len(), 2);
        let theirs = UsageRow::spend(&s.usage_of(&subs).unwrap());
        assert!((theirs.usd() - 0.00032).abs() < 1e-12);
        assert_eq!(theirs.unpriced(), 1_100);
        drop(s);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn an_older_usage_table_gains_the_cost_columns() {
        let c = rusqlite::Connection::open_in_memory().unwrap();
        c.execute_batch(
            "CREATE TABLE token_usage (thread_id TEXT NOT NULL, at INTEGER NOT NULL, agent TEXT NOT NULL, model TEXT,
               input INTEGER NOT NULL, output INTEGER NOT NULL, cache_read INTEGER NOT NULL, cache_write INTEGER NOT NULL);
             INSERT INTO token_usage VALUES ('t', 1, 'codex', 'gpt-5.6-luna', 10, 5, 0, 0);",
        )
        .unwrap();
        migrate(&c).unwrap();
        migrate(&c).unwrap();
        let got = c
            .query_row(&format!("SELECT {ROW_COLS} FROM token_usage"), [], row)
            .unwrap();
        assert_eq!(got.cost, None);
        assert_eq!(got.tokens.output, 5);
    }

    #[test]
    fn activity_is_prompts_and_turn_ends_in_the_window() {
        let s = Store::in_memory().unwrap();
        let t = s
            .create_thread(None, AgentId::Codex, None, Effort::High, HandHolding::Auto)
            .unwrap();
        let items = vec![
            user("yesterday", 500, false),
            Item::TurnEnd {
                at: 900,
                took_secs: 400,
            },
            user("go", 1_000, false),
            Item::Assistant { text: "ok".into() },
            Item::TurnEnd {
                at: 1_200,
                took_secs: 12,
            },
            user("/model", 1_300, true),
            // Sent by a resume at a limit's reset, not by the user.
            user(crate::limit::CONTINUE, 1_400, false),
            Item::User {
                text: "no time".into(),
                images: vec![],
                at: None,
                resume: None,
                aside: false,
            },
            user("later", 5_000, false),
        ];
        let mut tr = crate::transcript::Transcript::unsaved(items);
        s.save_transcript(&t.id, &mut tr).unwrap();
        let got: Vec<Activity> = s
            .activity_between(1_000, 5_000)
            .unwrap()
            .into_iter()
            .map(|(_, a)| a)
            .collect();
        assert_eq!(
            got,
            vec![
                Activity::Prompt { at: 1_000 },
                Activity::TurnEnd {
                    at: 1_200,
                    took_secs: 12
                }
            ]
        );
        assert_eq!(
            s.with_transcripts(&[t.id.clone(), "other".into()]).unwrap(),
            HashSet::from([t.id.clone()])
        );
        assert_eq!(s.threads_since(0).unwrap().len(), 1);
        // Turns that failed or were stopped are kept apart, and come after the transcript's.
        s.record_stop(&t.id, 1_500, 30, true).unwrap();
        s.record_stop(&t.id, 6_000, 5, false).unwrap();
        let got: Vec<Activity> = s
            .activity_between(1_000, 5_000)
            .unwrap()
            .into_iter()
            .map(|(_, a)| a)
            .collect();
        assert_eq!(
            got.last(),
            Some(&Activity::TurnStopped {
                at: 1_500,
                took_secs: 30,
                failed: true
            })
        );
        assert_eq!(got.len(), 3);
        assert!(s.threads_since(t.updated_at + 1).unwrap().is_empty());
    }

    fn failures(s: &Store) -> usize {
        s.activity_between(0, i64::MAX)
            .unwrap()
            .into_iter()
            .filter(|(_, a)| matches!(a, Activity::TurnStopped { failed: true, .. }))
            .count()
    }

    #[test]
    fn a_recovered_turn_isnt_counted_as_failed_and_a_users_stop_never_is() {
        let s = Store::in_memory().unwrap();
        let t = s
            .create_thread(
                None,
                AgentId::ClaudeCode,
                None,
                Effort::High,
                HandHolding::Auto,
            )
            .unwrap();
        // The network failed the turn and Trek took it up again: a stop, not a failure.
        s.record_stop_why(
            &t.id,
            1_000,
            20,
            false,
            Some("API Error: Can't reach the API server (ENOTFOUND)"),
        )
        .unwrap();
        // Stopped by the user, though the agent put it as an error.
        s.record_stop_why(&t.id, 2_000, 5, true, Some("Interrupted"))
            .unwrap();
        // Failed again, and Trek is still trying.
        s.record_stop_why(&t.id, 3_000, 1, false, Some("ECONNREFUSED"))
            .unwrap();
        assert_eq!(failures(&s), 0);
        assert!(s.failed_turns(0, i64::MAX).unwrap().is_empty());
        // Recovery gave up: the turn's latest stop failed after all, and says why. It's one
        // turn: nothing is added for it.
        s.fail_last_stop(&t.id, "ECONNREFUSED. Trek tried again 5 times and gave up")
            .unwrap();
        assert_eq!(failures(&s), 1);
        assert_eq!(s.activity_between(0, i64::MAX).unwrap().len(), 3);
        assert_eq!(
            s.failed_turns(0, i64::MAX).unwrap(),
            vec![FailedTurn {
                thread_id: t.id.clone(),
                at: 3_000,
                reason: Some("ECONNREFUSED. Trek tried again 5 times and gave up".into()),
            }]
        );
        assert!(s.failed_turns(0, 3_000).unwrap().is_empty());
    }

    #[test]
    fn stops_recorded_before_reasons_get_theirs_from_the_transcript() {
        let s = Store::in_memory().unwrap();
        let t = s
            .create_thread(
                None,
                AgentId::ClaudeCode,
                None,
                Effort::High,
                HandHolding::Auto,
            )
            .unwrap();
        let items = vec![
            user("go", 1_000, false),
            Item::Error {
                text: "Claude Code exited unexpectedly".into(),
            },
            user("again", 2_000, false),
            Item::Notice {
                text: "Interrupted".into(),
            },
        ];
        let mut tr = crate::transcript::Transcript::unsaved(items);
        s.save_transcript(&t.id, &mut tr).unwrap();
        let at = 50_000_000;
        s.with(|c| {
            c.execute(
                "UPDATE items SET created_at = CASE json_extract(data, '$.kind')
                   WHEN 'error' THEN ?2 - 1000 WHEN 'notice' THEN ?2 + 300000 ELSE created_at END
                 WHERE thread_id = ?1",
                params![t.id, at],
            )?;
            // A crash, the user's stop, and one with nothing near it.
            c.execute(
                "INSERT INTO turn_stops (thread_id, at, took_secs, failed)
                 VALUES (?1, ?2, 3, 1), (?1, ?2 + 300500, 3, 1), (?1, ?2 + 3600000, 3, 1)",
                params![t.id, at],
            )
        })
        .unwrap();
        s.with(backfill_stop_reasons).unwrap();
        let got: Vec<(i64, Option<String>)> = s
            .failed_turns(0, i64::MAX)
            .unwrap()
            .into_iter()
            .map(|f| (f.at - at, f.reason))
            .collect();
        // The stop nearest "Interrupted" was the user's: it never failed.
        assert_eq!(
            got,
            vec![
                (3_600_000, None),
                (0, Some("Claude Code exited unexpectedly".into())),
            ]
        );
        assert_eq!(failures(&s), 2);
    }
}
