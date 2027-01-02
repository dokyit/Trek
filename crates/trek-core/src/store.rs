//! SQLite persistence for projects, threads and transcript items.
//!
//! Transcripts are append-only: every item is a row with a stable id (uuid v7) and a `seq` that
//! orders it within its thread. Saving a live transcript writes only the rows that are new,
//! changed or gone (`save_transcript`), so long threads stay cheap to save mid-turn.

mod adopted;
mod context;
mod deleted;
mod levels;
mod pr_checks;
mod restart;
mod search;
mod steps;
mod sub_logs;
mod team;
mod team_posts;
mod unread;
mod usage;

pub use adopted::AdoptedWorktree;
use deleted::DELETED;
pub use restart::Unsent;
pub use search::{INDEX_MAX_BYTES, ImportedToIndex, SearchHit, fts_query};
pub use sub_logs::{StoredSubLog, SubLogChange};
pub use team::TeamMember;
use unread::whole;
pub use unread::{Lost, own_key, spare_key};
pub use usage::{
    Activity, FailedTurn, PR_ROW, PrEvent, ToolEvent, ToolKind, UsageRow, Wait, WaitKind,
    WaitOutcome,
};

use crate::import::ImportedThread;
use crate::transcript::Transcript;
use crate::types::{AgentId, Effort, HandHolding, RunState, ThreadSource};
use crate::worktree::Worktree;
use anyhow::Result;
use rusqlite::{Connection, OpenFlags, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};
use trek_i18n::{Said, said};

/// A thread's id and those of its side chats and sub-agents, theirs too, all the way down. Not one
/// that can't be read: that row stays.
fn family_ids(c: &Connection, id: &str) -> rusqlite::Result<Vec<String>> {
    let mut st = c.prepare(
        "WITH RECURSIVE family(id) AS (SELECT ?1 UNION SELECT t.id FROM threads t JOIN family f ON t.side_of = f.id OR t.parent_id = f.id)
         SELECT id FROM family",
    )?;
    whole(
        st.query_map([id], |r| r.get(0))?,
        "a thread's side chat or sub-agent",
    )
}

/// Lock `m` even if a panic poisoned it: a transaction a panic cut short rolls back as it's
/// dropped, so the connection is as good as before, and one panic doesn't fail every later call.
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The schema this build writes, kept in `PRAGMA user_version`. Bump it when older builds would
/// lose data they can't read: a new `Item` kind, say, which they leave out of transcripts.
pub const SCHEMA_VERSION: u32 = 1;

pub fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

#[derive(Debug, Clone, PartialEq)]
pub struct Project {
    pub id: String,
    pub path: PathBuf,
    pub name: String,
    pub updated_at: i64,
    /// `owner/repo` from the origin remote, when there is one.
    pub remote: Option<String>,
    pub is_repo: bool,
    /// `remote` may be out of date, or not known at all: the folder's files are only in the
    /// cloud, and reading them would have waited (`repo_facts::fetch`).
    pub in_the_cloud: bool,
}

impl Project {
    fn from_row(id: String, path: String, name: String, updated_at: i64) -> Project {
        let path = PathBuf::from(path);
        let (facts, whole) = crate::repo_facts::of(&path);
        Project {
            remote: facts.remote,
            is_repo: facts.is_repo,
            in_the_cloud: !whole,
            id,
            path,
            name,
            updated_at,
        }
    }

    /// What a list of projects calls it: its name, then its `owner/repo` when it has one. A name
    /// that is the repo's own isn't said twice: `owner/repo` alone.
    pub fn label(&self) -> String {
        match &self.remote {
            Some(remote) if remote.rsplit('/').next() == Some(self.name.as_str()) => remote.clone(),
            Some(remote) => format!("{}  ·  {remote}", self.name),
            None => self.name.clone(),
        }
    }

    /// Folders that look like real work (a repo, or one the user opened), not scratch or home.
    pub fn is_workspace(&self, user_added: &[String]) -> bool {
        if user_added
            .iter()
            .any(|p| std::path::Path::new(p) == self.path)
        {
            return true;
        }
        let home = crate::paths::home();
        let junk = [
            home.clone(),
            home.join("Downloads"),
            home.join("Desktop"),
            home.join("Documents"),
        ];
        if junk.contains(&self.path)
            || self.path.starts_with("/tmp")
            || self.path.starts_with("/private")
        {
            return false;
        }
        if self.path.starts_with(home.join("Documents/Codex")) {
            return false;
        }
        self.is_repo
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Thread {
    pub id: String,
    pub project_id: Option<String>,
    pub title: String,
    pub agent: AgentId,
    pub model: Option<String>,
    pub effort: Effort,
    pub hand_holding: HandHolding,
    pub source: ThreadSource,
    /// The agent's own session/thread id, used to resume.
    pub native_id: Option<String>,
    pub cwd: Option<PathBuf>,
    pub branch: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
    pub last_seen_at: i64,
    pub settled_at: Option<i64>,
    pub pinned_at: Option<i64>,
    pub snoozed_until: Option<i64>,
    pub archived_at: Option<i64>,
    pub run_state: RunState,
    pub additions: i64,
    pub deletions: i64,
    /// Set for side chats: the thread they were opened from. Hidden from the sidebar.
    pub side_of: Option<String>,
    /// Exempt from auto-settle (set from the thread's context menu).
    pub never_settle: bool,
    /// The title the last import gave it; a different current title is one the user typed.
    pub imported_title: Option<String>,
    /// Why an import archived it: the `import::Skip` rule it matched (by key), or
    /// `import::DELETED`. Brought back if a later import finds it as a conversation again; never
    /// when it's `import::REMOVED`, as the user deleted it.
    pub import_hidden: Option<String>,
    /// The user chose to keep it although a rule matches it ("Show in sidebar" in Settings).
    pub import_kept: bool,
    /// The thread runs in a worktree of its own (then `cwd` is the worktree's folder).
    pub worktree: Option<Worktree>,
    /// The latest point in the agent's session (`native_id`) that a later message can be traced
    /// back to (see `ResumePoint::after`).
    pub native_at: Option<String>,
    /// How the next session picks the conversation up after a rewind or a fork; cleared once
    /// that session has started.
    pub reopen: Option<crate::rewind::Reopen>,
    /// Its agent hit a usage limit: paused until the limit resets (and what to send then).
    pub paused: Option<crate::limit::Pause>,
    /// Set for sub-agents: the thread whose agent started this one (`delegate_task`). Hidden from
    /// the sidebar (they show inline in their parent) but found by search.
    pub parent_id: Option<String>,
    /// Set for threads an agent started (`start_thread`): the thread whose agent did. A thread of
    /// the user's like any other (in the sidebar), which that agent can follow and message. A
    /// handoff's thread inherits it from the thread it continues.
    pub started_by: Option<String>,
    /// Set for a thread that took over another's work (`handoff`): the thread it continues.
    pub continued_from: Option<String>,
    /// The agent that started it (`started_by`) hears when it finishes or needs the user
    /// (`start_thread`'s `notify`).
    pub notify_starter: bool,
    /// A chat of Editor mode's AI side bar, about the code open there: listed only there (its
    /// tabs and history), never with the threads of Agents mode (the sidebar, inbox, Basecamp,
    /// search, phones). Threads made before there were editor chats stay Agents threads.
    pub editor_chat: bool,
    /// A request of a board of designs, which is where it's listed: with the other threads only
    /// while it waits for the user's answer. Whatever else comes of it is said on the board.
    pub for_board: bool,
    /// Muse started it, or it was made from one Muse did (`bots::muse_control`): outside text
    /// is at work in it, so it keeps to the safest access, whatever becomes of Muse, until the
    /// person lets it have more ([`Self::muse_allowed`]).
    pub from_muse: bool,
    /// The person let this one of Muse's run above asking first: it's held to nothing their own
    /// threads aren't from then on.
    pub muse_allowed: bool,
    /// Made (a fork, a handoff, a start) from a thread that isn't Muse's to know of, such as
    /// another app's or a bot's: nor is this one, with what was in that in it.
    pub kept_from_muse: bool,
    /// The account its agent runs on (`accounts::Account::id`). `None`: the user's normal login.
    /// Its session lives in that account's folder, so moving it to another starts a new one.
    pub account: Option<String>,
}

/// Sidebar section, computed from thread state (T3 Code's inbox model).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Section {
    Pinned,
    Inbox,
    Working,
    Snoozed,
    Settled,
}

impl Section {
    pub fn label(self) -> &'static str {
        match self {
            Section::Pinned => "Pinned",
            Section::Inbox => "Inbox",
            Section::Working => "Working",
            Section::Snoozed => "Snoozed",
            Section::Settled => "Settled",
        }
    }
}

impl Thread {
    /// The conversation goes on in a session Trek started: the thread is Trek's own from now on.
    /// The branch an import recorded is only where the agent once ran; Trek ties a thread to a
    /// branch once it commits there (and settles it when that's merged), so it goes.
    pub fn become_trek_thread(&mut self) {
        if self.source != ThreadSource::Trek {
            self.source = ThreadSource::Trek;
            self.branch = None;
        }
    }

    pub fn is_unseen(&self) -> bool {
        self.updated_at > self.last_seen_at
    }

    /// Waiting on the user: a question or approval, or a failure they haven't settled (settling
    /// it is acknowledging it; it stays Failed, so moving it back to the inbox brings it back).
    pub fn needs_you(&self) -> bool {
        self.run_state == RunState::NeedsYou
            || (self.run_state == RunState::Failed && self.settled_at.is_none() && !self.for_board)
    }

    pub fn section(&self, now: i64) -> Option<Section> {
        if self.parent_id.is_some() || (self.for_board && !self.needs_you()) {
            return None;
        }
        self.own_section(now)
    }

    /// Where the thread would sit on its own, a sub-agent too (a search lists those).
    pub fn own_section(&self, now: i64) -> Option<Section> {
        if self.archived_at.is_some() || self.side_of.is_some() || self.editor_chat {
            return None;
        }
        if self.pinned_at.is_some() {
            return Some(Section::Pinned);
        }
        // Snoozed threads raise their hand when they need you.
        if self.snoozed_until.is_some_and(|t| t > now) && !self.needs_you() {
            return Some(Section::Snoozed);
        }
        if self.needs_you() {
            return Some(Section::Inbox);
        }
        if self.settled_at.is_some() {
            return Some(Section::Settled);
        }
        if self.run_state == RunState::Working {
            return Some(Section::Working);
        }
        Some(Section::Inbox)
    }

    /// Whether auto-settle applies now: the wait runs from the thread's last activity, the last
    /// time the user looked at it (or moved it back to the inbox), or the end of its snooze. A
    /// snoozed thread is left alone until it wakes, then gets the full wait again.
    pub fn should_auto_settle(&self, now: i64, after_days: u32) -> bool {
        let last_seen_in_inbox = self
            .updated_at
            .max(self.last_seen_at)
            .max(self.snoozed_until.unwrap_or(0));
        after_days > 0
            && !self.never_settle
            && self.settled_at.is_none()
            && self.pinned_at.is_none()
            && self.run_state == RunState::Idle
            && !self.is_unseen()
            && now - last_seen_in_inbox > after_days as i64 * 86_400_000
    }

    /// Urgency for sorting inside Inbox: needs-you first, then unseen, then recency.
    pub fn inbox_rank(&self) -> (u8, i64) {
        let class = match (self.run_state, self.is_unseen()) {
            (RunState::NeedsYou, _) => 0,
            (RunState::Failed, _) => 1,
            (_, true) => 2,
            _ => 3,
        };
        (class, -self.updated_at)
    }
}

/// A transcript entry. Stored as JSON so new kinds don't need migrations.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Item {
    User {
        text: String,
        /// Attached image paths (screenshots, snapshots).
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        images: Vec<String>,
        /// When it was sent (unix ms); absent when the source didn't record it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        at: Option<i64>,
        /// Where the agent's own session stood just before it, so a rewind can take the agent
        /// back there; absent when that isn't known (the message started a session, say).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        resume: Option<ResumePoint>,
        /// Not a prompt: a command Trek answered itself (`/model`), or a typed answer to the
        /// agent's question. It neither starts a turn nor is somewhere to rewind to.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        aside: bool,
    },
    Assistant {
        text: String,
    },
    /// Marks the end of a response: when it finished and how long the turn took.
    TurnEnd {
        at: i64,
        took_secs: u32,
    },
    Reasoning {
        text: String,
    },
    Tool {
        id: String,
        title: String,
        detail: String,
        output: String,
        status: ToolStatus,
    },
    Notice {
        #[serde(flatten)]
        text: Said,
    },
    Error {
        #[serde(flatten)]
        text: Said,
    },
    /// The agent stopped at a usage limit: what it said, and when the limit resets.
    Limit {
        text: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        resets_at: Option<i64>,
        #[serde(default)]
        scope: crate::limit::LimitScope,
    },
    /// The thread moved to another agent mid-conversation: the new one starts from a recap.
    /// Agents by `AgentId::key()`, models by id, and each side as it was named then ("Claude
    /// Opus 5.5"), so a renamed model or a later default doesn't change it.
    Handoff {
        from: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        from_model: Option<String>,
        to: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        to_model: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        from_name: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        to_name: Option<String>,
    },
}

/// A point in an agent's own session: resuming `session` there brings back the conversation up to
/// it and nothing after.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResumePoint {
    /// The agent's session id (a thread's `native_id`).
    pub session: String,
    /// The agent's id for the last thing in the session before the point: a message (Claude
    /// Code) or a turn (Codex). Absent when the session had nothing before it yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<String>,
}

/// The English of `interrupted`, which a turn's end is told by.
pub const INTERRUPTED: &str = "Interrupted";

/// The notice ending a turn that was stopped.
pub fn interrupted() -> Said {
    said!("notice-interrupted")
}

/// The English of `interrupted_by_quit`.
pub const INTERRUPTED_BY_QUIT: &str = "Interrupted: Trek closed before this turn finished";

/// The notice ending a turn that Trek quit (or crashed) in the middle of.
pub fn interrupted_by_quit() -> Said {
    said!("notice-interrupted-by-quit")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolStatus {
    Running,
    Done,
    Failed,
    /// The user declined it.
    Denied,
    /// Cut off before it could end: Trek quit (or the Mac went down) under it, its session went,
    /// or the user had it stopped so their message was read now. It didn't fail; how much of its
    /// work it did isn't known.
    Interrupted,
}

/// What a step the user had stopped for their message gives back, to the agent too: it may have
/// done part of its work, and can be run again.
pub const STOPPED_TO_READ: &str = "Stopped before it ended: the user sent a message and wanted it read now. It may have done part of its work. Read the message, then run it again if it's still needed.";

/// What a parent hears where its sub-agent's report came and can't be read.
const REPORT_UNREAD: &str =
    "It came back, but its report can't be read. Its thread has the answer.";

/// How what the user said no to reads, as the agents Trek runs answer it: Claude Code (Trek's
/// own deny, and the CLI's), the direct and ACP agents, and Codex.
const DECLINED: &[&str] = &[
    "The user declined",
    "The user doesn't want to proceed",
    "The user rejected",
    "The user isn't ready to approve this plan",
    "The user skipped these questions",
    "User rejected this tool call",
    "Tool execution was rejected: User rejected",
    "Permission denied by user",
    "Not run: the user declined",
    "{\"message\":\"The user rejected",
    // A permission rule the user set in Trek: their no, given ahead of time.
    "Refused by a permission rule the user set",
    // One that only might apply, because Trek can't read the line: still their no.
    crate::permission_rules::UNSURE,
];

impl ToolStatus {
    /// How a call that ended is recorded, from whether its agent said it went well and what it
    /// answered: the user declining it is `Denied`, and an agent started in the background whose
    /// launch went well is `Done` (how the agent itself ends is its task's), whatever the agent
    /// called them. One stopped so the user's message was read now was cut off, not failed.
    /// Anything else that didn't go well is `Failed`.
    pub fn ended(ok: bool, output: &str) -> Self {
        let out = output.trim_start();
        if ok || launched_in_background(out) {
            ToolStatus::Done
        } else if out.starts_with(STOPPED_TO_READ) {
            ToolStatus::Interrupted
        } else if DECLINED.iter().any(|d| out.starts_with(d)) {
            ToolStatus::Denied
        } else {
            ToolStatus::Failed
        }
    }

    /// Whether it went other than as asked: failed, declined or cut off.
    pub fn fell_short(self) -> bool {
        matches!(
            self,
            ToolStatus::Failed | ToolStatus::Denied | ToolStatus::Interrupted
        )
    }
}

/// Whether a call's answer is Claude Code's for a sub-agent started in the background: the call
/// is done as it answers, and the agent goes on by itself.
pub fn launched_in_background(output: &str) -> bool {
    output
        .trim_start()
        .starts_with("Async agent launched successfully")
}

/// A file checkpoint: the working tree of `repo` as message `item_id` was sent (see `checkpoint`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Checkpoint {
    pub item_id: String,
    pub repo: PathBuf,
    pub sha: String,
    pub created_at: i64,
}

impl Checkpoint {
    fn from_row(r: &rusqlite::Row) -> rusqlite::Result<Checkpoint> {
        Ok(Checkpoint {
            item_id: r.get(0)?,
            repo: PathBuf::from(r.get::<_, String>(1)?),
            sha: r.get(2)?,
            created_at: r.get(3)?,
        })
    }
}

/// What an import did to one session's thread.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Upserted {
    pub added: bool,
    pub retitled: bool,
    pub hidden: bool,
    pub restored: bool,
    /// A rule keeps it out of the sidebar: never added, or archived by an import.
    pub left_out: bool,
}

#[derive(Clone)]
pub struct Store {
    conn: Arc<Mutex<Connection>>,
    /// Held while an imported transcript is (re)indexed: that runs over many transactions, and
    /// two passes over the same thread mustn't interleave.
    indexer: Arc<Mutex<()>>,
    /// A second, read-only connection for searches. WAL lets it read while `conn` writes, so a
    /// search ranking a big history never holds up a save on the main thread. `None` in memory
    /// (a second connection would open another, empty, database): searches share `conn`.
    reader: Option<Arc<Mutex<Connection>>>,
    /// The database's schema version, when a newer Trek wrote it (see `newer_schema`).
    newer_schema: Option<u32>,
    /// Each thread's transcript as a plain-text log beside the database (`session_log`), kept in
    /// step by `save_transcript`. `None` in memory.
    logs: Option<Arc<Mutex<crate::session_log::Logs>>>,
    /// The access level a thread made for an imported session starts at (`set_import_level`):
    /// the user's own default, as a new thread's. Supervised until the app says.
    import_level: Arc<Mutex<HandHolding>>,
    /// What Trek's own list says threads may run at (`keep_levels`).
    levels: levels::Levels,
    /// The user's things in here that couldn't be read, and those they were told of (`unread`).
    missing: unread::Missing,
    told: unread::Missing,
}

const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS projects (
  id TEXT PRIMARY KEY, path TEXT NOT NULL UNIQUE, name TEXT NOT NULL,
  created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS threads (
  id TEXT PRIMARY KEY, project_id TEXT, title TEXT NOT NULL, agent TEXT NOT NULL,
  model TEXT, effort TEXT NOT NULL, hand_holding TEXT NOT NULL, source TEXT NOT NULL,
  native_id TEXT, cwd TEXT, branch TEXT,
  created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL, last_seen_at INTEGER NOT NULL,
  settled_at INTEGER, pinned_at INTEGER, snoozed_until INTEGER, archived_at INTEGER,
  run_state TEXT NOT NULL DEFAULT 'idle', additions INTEGER NOT NULL DEFAULT 0, deletions INTEGER NOT NULL DEFAULT 0,
  UNIQUE(source, native_id)
);
CREATE INDEX IF NOT EXISTS threads_project ON threads(project_id, updated_at);
"#;

/// Transcript rows. `pk` is the full-text index's rowid; `id` is the item's stable identity.
/// Trek passes uuid v7 ids; the default (a random v4 uuid) is for older Trek builds sharing the
/// database, which insert rows without one. SQLite only takes an expression default in CREATE
/// TABLE (not ADD COLUMN), hence the table rebuilds in `migrate_items`.
const ITEMS_TABLE: &str = "CREATE TABLE IF NOT EXISTS items (
  pk INTEGER PRIMARY KEY,
  id TEXT NOT NULL UNIQUE DEFAULT (lower(hex(randomblob(4)) || '-' || hex(randomblob(2)) || '-4' || substr(hex(randomblob(2)), 2) || '-'
    || substr('89ab', 1 + (random() & 3), 1) || substr(hex(randomblob(2)), 2) || '-' || hex(randomblob(6)))),
  thread_id TEXT NOT NULL, seq INTEGER NOT NULL, data TEXT NOT NULL, created_at INTEGER NOT NULL,
  UNIQUE (thread_id, seq)
)";

fn enum_str<T: Serialize>(v: &T) -> String {
    serde_json::to_value(v)
        .ok()
        .and_then(|v| v.as_str().map(String::from))
        .unwrap_or_default()
}

fn enum_from<T: for<'de> Deserialize<'de> + Default>(s: &str) -> T {
    serde_json::from_value(serde_json::Value::String(s.into())).unwrap_or_default()
}

/// Project root for a working directory: the enclosing git repo (the main checkout, for one of
/// Trek's own worktrees), else the folder itself.
pub fn project_root(cwd: &Path) -> PathBuf {
    project_root_in(cwd, &crate::worktree::worktrees_dir())
}

/// [`project_root`], with Trek's worktrees under `trek_worktrees`. Only those belong to their main
/// checkout: a worktree the user made themselves (by hand, or with another tool) is a project of
/// its own, as it's opened.
fn project_root_in(cwd: &Path, trek_worktrees: &Path) -> PathBuf {
    let mut dir = Some(cwd);
    while let Some(d) = dir {
        if d.join(".git").exists() {
            let main = d
                .starts_with(trek_worktrees)
                .then(|| crate::worktree::main_checkout(d))
                .flatten();
            return main.unwrap_or_else(|| d.to_path_buf());
        }
        dir = d.parent();
    }
    cwd.to_path_buf()
}

/// Columns added to `threads` since the first release, in order.
const THREAD_COLUMNS_ADDED: &[(&str, &str)] = &[
    ("side_of", "TEXT"),
    ("never_settle", "INTEGER NOT NULL DEFAULT 0"),
    ("imported_title", "TEXT"),
    ("import_hidden", "TEXT"),
    ("import_kept", "INTEGER NOT NULL DEFAULT 0"),
    ("worktree_path", "TEXT"),
    ("worktree_branch", "TEXT"),
    ("worktree_base", "TEXT"),
    ("native_at", "TEXT"),
    ("reopen", "TEXT"),
    ("paused", "TEXT"),
    ("parent_id", "TEXT"),
    ("started_by", "TEXT"),
    ("continued_from", "TEXT"),
    ("notify_starter", "INTEGER NOT NULL DEFAULT 0"),
    ("editor_chat", "INTEGER NOT NULL DEFAULT 0"),
    ("account", "TEXT"),
    ("from_muse", "INTEGER NOT NULL DEFAULT 0"),
    ("kept_from_muse", "INTEGER NOT NULL DEFAULT 0"),
    ("muse_allowed", "INTEGER NOT NULL DEFAULT 0"),
    ("for_board", "INTEGER NOT NULL DEFAULT 0"),
];

/// Threads from before `kept_from_muse`: what each was made from, as far as it's recorded. A fork
/// only has its title to tell it by, not what it's a fork of, so all of those are kept back; a
/// handoff or a start is where the thread it came from is, or where that's gone.
const KEEP_FROM_MUSE: &str = "WITH RECURSIVE
   came(id, source) AS (
     SELECT id, continued_from FROM threads WHERE continued_from IS NOT NULL
     UNION SELECT id, started_by FROM threads WHERE started_by IS NOT NULL),
   kept(id) AS (
     SELECT id FROM threads WHERE title LIKE '% (fork)' OR parent_id IS NOT NULL OR side_of IS NOT NULL
       OR editor_chat = 1 OR source <> 'trek' OR imported_title IS NOT NULL
     UNION SELECT id FROM came WHERE source NOT IN (SELECT id FROM threads)
     UNION SELECT came.id FROM came JOIN kept ON came.source = kept.id)
 UPDATE threads SET kept_from_muse = 1 WHERE id IN (SELECT id FROM kept)";

/// Migrations; each is a no-op once applied. Run inside one transaction (`with_connection`), so
/// a failure leaves the database as it was rather than half migrated.
fn migrate(conn: &Connection) -> rusqlite::Result<()> {
    let have: HashSet<String> = conn
        .prepare("SELECT name FROM pragma_table_info('threads')")?
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    for (name, decl) in THREAD_COLUMNS_ADDED {
        if !have.contains(*name) {
            conn.execute(&format!("ALTER TABLE threads ADD COLUMN {name} {decl}"), [])?;
        }
    }
    if !have.contains("kept_from_muse") {
        conn.execute(KEEP_FROM_MUSE, [])?;
    }
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS checkpoints (
           thread_id TEXT NOT NULL, item_id TEXT NOT NULL, repo TEXT NOT NULL, sha TEXT NOT NULL, created_at INTEGER NOT NULL,
           PRIMARY KEY (thread_id, item_id)
         );
         CREATE TABLE IF NOT EXISTS retired_sessions (native_id TEXT PRIMARY KEY, thread_id TEXT NOT NULL);
         CREATE TABLE IF NOT EXISTS wakes (
           child_id TEXT PRIMARY KEY, parent_id TEXT NOT NULL, report TEXT, created_at INTEGER NOT NULL
         );
         CREATE TABLE IF NOT EXISTS tool_lines (
           thread_id TEXT NOT NULL, tool_id TEXT NOT NULL, added INTEGER NOT NULL, removed INTEGER NOT NULL,
           PRIMARY KEY (thread_id, tool_id)
         );
         CREATE TABLE IF NOT EXISTS told_notes (thread_id TEXT PRIMARY KEY, notes TEXT NOT NULL);
         CREATE TABLE IF NOT EXISTS reviews (thread_id TEXT PRIMARY KEY, data TEXT NOT NULL);
         CREATE TABLE IF NOT EXISTS review_notes (thread_id TEXT PRIMARY KEY, data TEXT NOT NULL);
         CREATE TABLE IF NOT EXISTS machine_starts (thread_id TEXT PRIMARY KEY, data TEXT NOT NULL);
         CREATE TABLE IF NOT EXISTS carried (thread_id TEXT PRIMARY KEY, data TEXT NOT NULL);
         CREATE TABLE IF NOT EXISTS schedules (key TEXT PRIMARY KEY, data TEXT NOT NULL);
         CREATE TABLE IF NOT EXISTS ide_chats (root TEXT PRIMARY KEY, data TEXT NOT NULL);",
    )?;
    let stop_reasons_added = usage::migrate(conn)?;
    conn.execute_batch(restart::SCHEMA)?;
    conn.execute_batch(adopted::SCHEMA)?;
    conn.execute_batch(context::SCHEMA)?;
    conn.execute_batch(steps::SCHEMA)?;
    conn.execute_batch(pr_checks::SCHEMA)?;
    conn.execute_batch(sub_logs::SCHEMA)?;
    conn.execute_batch(team::SCHEMA)?;
    conn.execute_batch(team_posts::SCHEMA)?;
    migrate_items(conn)?;
    if stop_reasons_added {
        usage::backfill_stop_reasons(conn)?;
    }
    search::ensure_schema(conn)
}

fn project_in(c: &Connection, path: &Path) -> rusqlite::Result<Project> {
    let root = project_root(path);
    let path_str = root.display().to_string();
    let name = root
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| path_str.clone());
    c.execute(
        "INSERT INTO projects(id, path, name, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?4)
         ON CONFLICT(path) DO NOTHING",
        params![uuid::Uuid::now_v7().to_string(), path_str, name, now_ms()],
    )?;
    c.query_row(
        "SELECT id, path, name, updated_at FROM projects WHERE path = ?1",
        [&path_str],
        |r| {
            Ok(Project::from_row(
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3).unwrap_or_default(),
            ))
        },
    )
}

/// Give every transcript row a stable id. Early databases keyed rows by (thread, seq) alone and
/// rewrote whole transcripts on every save; their rows move into the new table as they are,
/// keeping their order and timestamps. Tables from before `id` had a default are rebuilt with
/// their ids and keys unchanged.
fn migrate_items(conn: &Connection) -> rusqlite::Result<()> {
    use rusqlite::types::Value as Cell;
    let exists = conn
        .prepare("SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'items'")?
        .exists([])?;
    if !exists {
        return conn.execute_batch(ITEMS_TABLE);
    }
    let id_default: Option<Option<String>> = conn
        .query_row(
            "SELECT dflt_value FROM pragma_table_info('items') WHERE name = 'id'",
            [],
            |r| r.get(0),
        )
        .optional()?;
    if matches!(id_default, Some(Some(_))) {
        return Ok(());
    }
    conn.execute_batch("ALTER TABLE items RENAME TO items_old")?;
    conn.execute_batch(ITEMS_TABLE)?;
    if id_default.is_some() {
        conn.execute_batch("INSERT INTO items (pk, id, thread_id, seq, data, created_at) SELECT pk, id, thread_id, seq, data, created_at FROM items_old")?;
    } else {
        let mut read = conn.prepare(
            "SELECT thread_id, seq, data, created_at FROM items_old ORDER BY thread_id, seq",
        )?;
        let mut write = conn.prepare(
            "INSERT INTO items (id, thread_id, seq, data, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
        )?;
        let mut rows = read.query([])?;
        while let Some(r) = rows.next()? {
            // Whatever a row has goes along: one that can't be read mustn't keep the rest closed.
            let (thread, seq, data, at): (Cell, Cell, Cell, Cell) =
                (r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?);
            write.execute(params![crate::transcript::new_id(), thread, seq, data, at])?;
        }
    }
    // The search triggers moved to the old table with the rename and go with it: have
    // `search::ensure_schema` set the index up again.
    conn.execute_batch("DROP TABLE items_old")?;
    if conn
        .prepare("SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'search_state'")?
        .exists([])?
    {
        conn.execute_batch("DELETE FROM search_state WHERE key = 'version'")?;
    }
    Ok(())
}

impl Store {
    pub fn open(path: &Path) -> Result<Store> {
        let mut store = Store::with_connection(Connection::open(path)?)?;
        let reader = Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_ONLY
                | OpenFlags::SQLITE_OPEN_NO_MUTEX
                | OpenFlags::SQLITE_OPEN_URI,
        )?;
        let _ = reader.execute_batch("PRAGMA synchronous = NORMAL; PRAGMA cache_size = -64000; PRAGMA mmap_size = 268435456;");
        store.reader = Some(Arc::new(Mutex::new(reader)));
        let dir = path
            .parent()
            .map_or_else(crate::paths::transcripts_dir, |p| p.join("transcripts"));
        store.logs = Some(Arc::new(Mutex::new(crate::session_log::Logs::new(dir))));
        Ok(store)
    }

    /// Let go of the database file, for this store and every clone of it (they share its
    /// connections): from now on they all read and write a database in memory, empty, and keep
    /// their transcripts' logs in the data folder as it is now. For "Delete all Trek data", which
    /// deletes the file next (Windows won't delete a file that's open).
    pub fn close(&self) -> Result<()> {
        let fresh = Store::in_memory()?;
        let lock = |m: &Arc<Mutex<Connection>>| {
            let mut guard = m.lock().unwrap_or_else(PoisonError::into_inner);
            std::mem::replace(&mut *guard, Connection::open_in_memory()?)
                .close()
                .map_err(|(_, e)| e)?;
            drop(guard);
            anyhow::Ok(())
        };
        {
            let mut mine = self.conn.lock().unwrap_or_else(PoisonError::into_inner);
            let mut theirs = fresh.conn.lock().unwrap_or_else(PoisonError::into_inner);
            std::mem::swap(&mut *mine, &mut *theirs);
        }
        // The file's connection, now in `fresh`, closes with it.
        drop(fresh);
        if let Some(reader) = &self.reader {
            lock(reader)?;
        }
        if let Some(logs) = &self.logs {
            *logs.lock().unwrap_or_else(PoisonError::into_inner) =
                crate::session_log::Logs::new(crate::paths::transcripts_dir());
        }
        Ok(())
    }

    pub fn open_default() -> Result<Store> {
        Store::open(&crate::paths::database_file())
    }

    pub fn in_memory() -> Result<Store> {
        let mut store = Store::with_connection(Connection::open_in_memory()?)?;
        // Tests keep transcript logs in their throwaway folder, as Trek does beside its
        // database; a store in memory for want of a database file keeps none.
        if crate::paths::isolated() {
            store.logs = Some(Arc::new(Mutex::new(crate::session_log::Logs::new(
                crate::paths::transcripts_dir(),
            ))));
        }
        Ok(store)
    }

    fn with_connection(mut conn: Connection) -> Result<Store> {
        // Not in a transaction: SQLite can't change the journal mode inside one. Only when it
        // needs changing, as that waits for other connections' locks.
        let mode: String = conn.query_row("PRAGMA journal_mode", [], |r| r.get(0))?;
        if !mode.eq_ignore_ascii_case("wal") {
            conn.execute_batch("PRAGMA journal_mode = WAL")?;
        }
        let _ = conn.execute_batch("PRAGMA synchronous = NORMAL; PRAGMA cache_size = -64000; PRAGMA mmap_size = 268435456; PRAGMA temp_store = MEMORY;");
        // IMMEDIATE takes the write lock up front: with another Trek migrating the same database,
        // this waits for it (or fails whole) instead of applying half the steps.
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let found: i64 = tx.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        tx.execute_batch(SCHEMA)?;
        migrate(&tx)?;
        if found < SCHEMA_VERSION as i64 {
            tx.pragma_update(None, "user_version", SCHEMA_VERSION)?;
        }
        tx.commit()?;
        let newer_schema =
            (found > SCHEMA_VERSION as i64).then(|| u32::try_from(found).unwrap_or(u32::MAX));
        if let Some(v) = newer_schema {
            tracing::warn!(
                "database schema {v} is newer than this build's {SCHEMA_VERSION}: transcript rows are kept as they are"
            );
        }
        Ok(Store {
            conn: Arc::new(Mutex::new(conn)),
            indexer: Arc::default(),
            reader: None,
            newer_schema,
            logs: None,
            import_level: Arc::new(Mutex::new(HandHolding::Supervised)),
            levels: Default::default(),
            missing: Default::default(),
            told: Default::default(),
        })
    }

    /// The database's schema version when a newer Trek build wrote it (`PRAGMA user_version`
    /// above [`SCHEMA_VERSION`]), else `None`. Its transcripts may hold rows this build can't
    /// read and leaves out, so writes that would remove transcript rows are refused while it's
    /// set; the app should say that this database belongs to a newer Trek.
    pub fn newer_schema(&self) -> Option<u32> {
        self.newer_schema
    }

    /// Fails while the database is from a newer Trek (`newer_schema`): removing transcript rows
    /// then could drop or misplace ones this build doesn't show.
    fn may_remove_items(&self) -> Result<()> {
        match self.newer_schema {
            Some(v) => anyhow::bail!(
                "this database is from a newer Trek (schema {v}, this build knows {SCHEMA_VERSION}): not removing transcript rows"
            ),
            None => Ok(()),
        }
    }

    fn with<R>(&self, f: impl FnOnce(&Connection) -> rusqlite::Result<R>) -> Result<R> {
        let conn = lock(&self.conn);
        Ok(f(&conn)?)
    }

    /// `with`, for reads that may take a while: on the read-only connection where there is one.
    fn reading<R>(&self, f: impl FnOnce(&Connection) -> rusqlite::Result<R>) -> Result<R> {
        let Some(reader) = &self.reader else {
            return self.with(f);
        };
        let conn = lock(reader);
        Ok(f(&conn)?)
    }

    /// Give back the memory both connections keep pages in (up to 64 MB each, filled by reading
    /// long transcripts and by indexing): what's wanted again is read again.
    pub fn shrink_memory(&self) {
        let shrink = |c: &Connection| c.execute_batch("PRAGMA shrink_memory;");
        if let Err(e) = self.with(shrink).and_then(|()| self.reading(shrink)) {
            tracing::warn!("give back the store's memory: {e:#}");
        }
    }

    /// The memory both connections keep pages in.
    #[cfg(test)]
    pub(crate) fn cached_bytes(&self) -> usize {
        let used = |c: &Connection| {
            let (mut now, mut most) = (0, 0);
            // SAFETY: the connection is open and held, and both counts are this function's own.
            unsafe {
                rusqlite::ffi::sqlite3_db_status(
                    c.handle(),
                    rusqlite::ffi::SQLITE_DBSTATUS_CACHE_USED,
                    &mut now,
                    &mut most,
                    0,
                )
            };
            Ok(usize::try_from(now).unwrap_or_default())
        };
        self.with(used).unwrap() + self.reading(used).unwrap()
    }

    // ---- projects ----

    pub fn ensure_project(&self, path: &Path) -> Result<Project> {
        self.with(|c| project_in(c, path))
    }

    pub fn projects(&self) -> Result<Vec<Project>> {
        self.with(|c| {
            let mut st = c.prepare(
                "SELECT p.id, p.path, p.name, MAX(p.updated_at, COALESCE(MAX(t.updated_at), 0)) AS u,
                   p.rowid AS row
                 FROM projects p LEFT JOIN threads t ON t.project_id = p.id AND t.archived_at IS NULL
                 GROUP BY p.id ORDER BY u DESC",
            )?;
            self.readable(st.query([])?, "projects", Lost::Project, |r| {
                // The time may be a thread's that can't be read: that one is left out, not this.
                let at = r.get(3).unwrap_or_default();
                Ok(Project::from_row(r.get(0)?, r.get(1)?, r.get(2)?, at))
            })
        })
    }

    /// `f`, and how many steps of SQLite's own its queries took: a query that reads more than it
    /// should takes more of them, on any machine.
    #[cfg(test)]
    pub(crate) fn counting_steps<R>(&self, f: impl FnOnce() -> R) -> (R, u64) {
        use std::ffi::{c_int, c_void};
        use std::sync::atomic::{AtomicU64, Ordering};
        unsafe extern "C" fn step(count: *mut c_void) -> c_int {
            // SAFETY: the counter below, which is never freed.
            unsafe { &*count.cast::<AtomicU64>() }.fetch_add(1, Ordering::Relaxed);
            0
        }
        let count: &'static AtomicU64 = Box::leak(Box::new(AtomicU64::new(0)));
        let watch = |every: c_int| {
            let conn = lock(&self.conn);
            // SAFETY: the connection is open and held, and `count` outlives it.
            unsafe {
                rusqlite::ffi::sqlite3_progress_handler(
                    conn.handle(),
                    every,
                    (every > 0).then_some(step),
                    std::ptr::from_ref(count).cast_mut().cast(),
                )
            };
        };
        watch(1);
        let out = f();
        watch(0);
        (out, count.load(Ordering::Relaxed))
    }

    // ---- threads ----

    const THREAD_COLS: &'static str = "id, project_id, title, agent, model, effort, hand_holding, source, native_id, cwd, branch, created_at, updated_at, last_seen_at, settled_at, pinned_at, snoozed_until, archived_at, run_state, additions, deletions, side_of, never_settle, imported_title, import_hidden, import_kept, worktree_path, worktree_branch, worktree_base, native_at, reopen, paused, parent_id, started_by, continued_from, notify_starter, editor_chat, account, from_muse, kept_from_muse, muse_allowed, for_board";

    fn row_to_thread(r: &rusqlite::Row) -> rusqlite::Result<Thread> {
        let from_muse = r.get::<_, i64>(38)? != 0;
        let muse_allowed = r.get::<_, i64>(40)? != 0;
        Ok(Thread {
            id: r.get(0)?,
            project_id: r.get(1)?,
            title: r.get(2)?,
            agent: AgentId::from_key(&r.get::<_, String>(3)?),
            model: r.get(4)?,
            effort: Effort::parse(&r.get::<_, String>(5)?).unwrap_or_default(),
            // One of Muse's at any other level was saved by a Trek that didn't hold it to this.
            hand_holding: match from_muse && !muse_allowed {
                true => crate::bots::access::Access::safe().level(),
                false => enum_from(&r.get::<_, String>(6)?),
            },
            source: ThreadSource::from_key(&r.get::<_, String>(7)?),
            native_id: r.get(8)?,
            cwd: r.get::<_, Option<String>>(9)?.map(PathBuf::from),
            branch: r.get(10)?,
            created_at: r.get(11)?,
            updated_at: r.get(12)?,
            last_seen_at: r.get(13)?,
            settled_at: r.get(14)?,
            pinned_at: r.get(15)?,
            snoozed_until: r.get(16)?,
            archived_at: r.get(17)?,
            run_state: enum_from(&r.get::<_, String>(18)?),
            additions: r.get(19)?,
            deletions: r.get(20)?,
            side_of: r.get(21)?,
            never_settle: r.get::<_, i64>(22)? != 0,
            imported_title: r.get(23)?,
            import_hidden: r.get(24)?,
            import_kept: r.get::<_, i64>(25)? != 0,
            worktree: match (
                r.get::<_, Option<String>>(26)?,
                r.get::<_, Option<String>>(27)?,
                r.get::<_, Option<String>>(28)?,
            ) {
                (Some(path), Some(branch), Some(base)) => Some(Worktree {
                    path: PathBuf::from(path),
                    branch,
                    base,
                }),
                _ => None,
            },
            native_at: r.get(29)?,
            reopen: r
                .get::<_, Option<String>>(30)?
                .and_then(|j| serde_json::from_str(&j).ok()),
            paused: r
                .get::<_, Option<String>>(31)?
                .and_then(|j| serde_json::from_str(&j).ok()),
            parent_id: r.get(32)?,
            started_by: r.get(33)?,
            continued_from: r.get(34)?,
            notify_starter: r.get::<_, i64>(35)? != 0,
            editor_chat: r.get::<_, i64>(36)? != 0,
            account: r.get(37)?,
            from_muse,
            kept_from_muse: r.get::<_, i64>(39)? != 0,
            muse_allowed,
            for_board: r.get::<_, i64>(41)? != 0,
        })
    }

    pub fn threads(&self) -> Result<Vec<Thread>> {
        self.with(|c| {
            let mut st = c.prepare(&format!(
                "SELECT {}, rowid AS row FROM threads WHERE archived_at IS NULL ORDER BY updated_at DESC",
                Self::THREAD_COLS
            ))?;
            let threads = self.readable_threads(st.query([])?)?;
            Ok(threads.into_iter().map(|t| self.levels.read(t)).collect())
        })
    }

    /// What the user archived, or archived with its project, newest first. Not what an import set
    /// aside (a helper session, one whose history is gone), nor sub-agents and side or editor
    /// chats, which have no row of their own to come back to.
    pub fn archived_threads(&self, limit: usize) -> Result<Vec<Thread>> {
        self.with(|c| {
            let mut st = c.prepare(&format!(
                "SELECT {}, rowid AS row FROM threads WHERE archived_at IS NOT NULL AND import_hidden IS NULL
                   AND parent_id IS NULL AND side_of IS NULL AND editor_chat = 0
                 ORDER BY archived_at DESC LIMIT ?1",
                Self::THREAD_COLS
            ))?;
            let threads = self.readable_threads(st.query([limit as i64])?)?;
            Ok(threads.into_iter().map(|t| self.levels.read(t)).collect())
        })
    }

    /// The sub-agents `parent` started, archived ones too, oldest first.
    pub fn sub_agents(&self, parent: &str) -> Result<Vec<Thread>> {
        self.with(|c| {
            let mut st = c.prepare(&format!(
                "SELECT {}, rowid AS row FROM threads WHERE parent_id = ?1 ORDER BY created_at",
                Self::THREAD_COLS
            ))?;
            let threads = self.readable_threads(st.query([parent])?)?;
            Ok(threads.into_iter().map(|t| self.levels.read(t)).collect())
        })
    }

    pub fn thread(&self, id: &str) -> Result<Option<Thread>> {
        self.with(|c| {
            c.query_row(
                &format!("SELECT {} FROM threads WHERE id = ?1", Self::THREAD_COLS),
                [id],
                Self::row_to_thread,
            )
            .optional()
            .map(|t| t.map(|t| self.levels.read(t)))
        })
    }

    pub fn create_thread(
        &self,
        cwd: Option<&Path>,
        agent: AgentId,
        model: Option<String>,
        effort: Effort,
        hand_holding: HandHolding,
    ) -> Result<Thread> {
        let project = cwd.map(|p| self.ensure_project(p)).transpose()?;
        let now = now_ms();
        let t = Thread {
            id: uuid::Uuid::now_v7().to_string(),
            project_id: project.map(|p| p.id),
            title: "New thread".into(),
            agent,
            model,
            effort,
            hand_holding,
            source: ThreadSource::Trek,
            native_id: None,
            cwd: cwd.map(Path::to_path_buf),
            branch: None,
            created_at: now,
            updated_at: now,
            last_seen_at: now,
            settled_at: None,
            pinned_at: None,
            snoozed_until: None,
            archived_at: None,
            run_state: RunState::Idle,
            additions: 0,
            deletions: 0,
            side_of: None,
            never_settle: false,
            imported_title: None,
            import_hidden: None,
            import_kept: false,
            worktree: None,
            native_at: None,
            reopen: None,
            paused: None,
            parent_id: None,
            started_by: None,
            continued_from: None,
            notify_starter: false,
            editor_chat: false,
            for_board: false,
            account: None,
            from_muse: false,
            kept_from_muse: false,
            muse_allowed: false,
        };
        self.save_thread(&t)?;
        Ok(t)
    }

    pub fn save_thread(&self, t: &Thread) -> Result<()> {
        let mut conn = lock(&self.conn);
        let tx = conn.transaction()?;
        Self::save_thread_in(&tx, &self.levels.write(t))?;
        tx.commit()?;
        Ok(())
    }

    fn save_thread_in(c: &Connection, t: &Thread) -> rusqlite::Result<()> {
        // An upsert, not INSERT OR REPLACE: the row stays put instead of being deleted and inserted
        // again on every save. Another thread holding the same agent session is merged into it.
        // Call inside a transaction.
        static SQL: LazyLock<String> = LazyLock::new(|| {
            let cols: Vec<&str> = Store::THREAD_COLS.split(", ").collect();
            let marks: Vec<String> = (1..=cols.len()).map(|i| format!("?{i}")).collect();
            let set: Vec<String> = cols[1..]
                .iter()
                .map(|c| format!("{c} = excluded.{c}"))
                .collect();
            format!(
                "INSERT INTO threads ({}) VALUES ({}) ON CONFLICT(id) DO UPDATE SET {}",
                cols.join(", "),
                marks.join(", "),
                set.join(", ")
            )
        });
        if let Some(native) = &t.native_id {
            let replaced: Vec<String> = c
                .prepare_cached(
                    "SELECT id FROM threads WHERE source = ?1 AND native_id = ?2 AND id <> ?3",
                )?
                .query_map(params![t.source.key(), native, t.id], |r| r.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            for gone in &replaced {
                Self::merge_thread_in(c, gone, &t.id)?;
            }
        }
        // Kept prepared: every change to a thread saves it (a run's state, its title, its time),
        // and an import saves each thread it finds, so the 42-column upsert isn't parsed and
        // planned again for each.
        c.prepare_cached(&SQL)?.execute(params![
            t.id,
            t.project_id,
            t.title,
            t.agent.key(),
            t.model,
            t.effort.as_str(),
            enum_str(&t.hand_holding),
            t.source.key(),
            t.native_id,
            t.cwd.as_ref().map(|p| p.display().to_string()),
            t.branch,
            t.created_at,
            t.updated_at,
            t.last_seen_at,
            t.settled_at,
            t.pinned_at,
            t.snoozed_until,
            t.archived_at,
            enum_str(&t.run_state),
            t.additions,
            t.deletions,
            t.side_of,
            t.never_settle as i64,
            t.imported_title,
            t.import_hidden,
            t.import_kept as i64,
            t.worktree.as_ref().map(|w| w.path.display().to_string()),
            t.worktree.as_ref().map(|w| w.branch.clone()),
            t.worktree.as_ref().map(|w| w.base.clone()),
            t.native_at,
            t.reopen
                .as_ref()
                .and_then(|r| serde_json::to_string(r).ok()),
            t.paused
                .as_ref()
                .and_then(|p| serde_json::to_string(p).ok()),
            t.parent_id,
            t.started_by,
            t.continued_from,
            t.notify_starter as i64,
            t.editor_chat as i64,
            t.account,
            t.from_muse as i64,
            t.kept_from_muse as i64,
            t.muse_allowed as i64,
            t.for_board as i64
        ])?;
        Ok(())
    }

    /// Fold thread `gone` into `into`, which holds the same agent session now: its side chats,
    /// sub-agents, awaited reports and retired sessions move over, and the rest of it goes (its
    /// own copy of the transcript, notes, review, usage). Its checkpoints stay for
    /// `checkpoint::prune_stale`, which drops their refs with them as it does any gone thread's.
    /// Not archived: `(source, native_id)` is unique, and a second thread of one session would
    /// be a duplicate anywhere it showed.
    fn merge_thread_in(c: &Connection, gone: &str, into: &str) -> rusqlite::Result<()> {
        c.execute(
            "UPDATE threads SET side_of = ?2 WHERE side_of = ?1 AND id <> ?2",
            params![gone, into],
        )?;
        c.execute(
            "UPDATE threads SET parent_id = ?2 WHERE parent_id = ?1 AND id <> ?2",
            params![gone, into],
        )?;
        c.execute(
            "UPDATE threads SET started_by = ?2 WHERE started_by = ?1 AND id <> ?2",
            params![gone, into],
        )?;
        c.execute(
            "UPDATE threads SET continued_from = ?2 WHERE continued_from = ?1 AND id <> ?2",
            params![gone, into],
        )?;
        // Where both were on a job: on the one that isn't left.
        c.execute(
            "DELETE FROM team_members WHERE thread_id = ?2 AND until IS NOT NULL
             AND EXISTS (SELECT 1 FROM team_members WHERE thread_id = ?1 AND until IS NULL)",
            params![gone, into],
        )?;
        c.execute(
            "UPDATE OR IGNORE team_members SET thread_id = ?2 WHERE thread_id = ?1",
            params![gone, into],
        )?;
        c.execute(
            "UPDATE OR IGNORE team_members SET lead_id = ?2 WHERE lead_id = ?1",
            params![gone, into],
        )?;
        // Nobody works for itself.
        c.execute(
            "DELETE FROM team_members WHERE thread_id = ?1 AND lead_id = ?1",
            params![into],
        )?;
        c.execute(
            "DELETE FROM wakes WHERE child_id = ?1 OR (parent_id = ?1 AND child_id = ?2)",
            params![gone, into],
        )?;
        c.execute(
            "UPDATE wakes SET parent_id = ?2 WHERE parent_id = ?1",
            params![gone, into],
        )?;
        c.execute(
            "UPDATE OR REPLACE awaited_threads SET thread_id = ?2 WHERE thread_id = ?1",
            params![gone, into],
        )?;
        c.execute(
            "UPDATE OR IGNORE team_hushed SET thread_id = ?2 WHERE thread_id = ?1",
            params![gone, into],
        )?;
        c.execute(
            "UPDATE OR IGNORE team_jobs SET thread_id = ?2 WHERE thread_id = ?1",
            params![gone, into],
        )?;
        c.execute(
            "UPDATE team_posts SET lead_id = ?2 WHERE lead_id = ?1",
            params![gone, into],
        )?;
        c.execute(
            "UPDATE team_posts SET thread_id = ?2 WHERE thread_id = ?1",
            params![gone, into],
        )?;
        c.execute(
            "UPDATE team_posts SET to_id = ?2 WHERE to_id = ?1",
            params![gone, into],
        )?;
        c.execute(
            "DELETE FROM awaited_replies WHERE thread_id IN (?1, ?2) AND by_thread IN (?1, ?2)",
            params![gone, into],
        )?;
        // Where both had one: an answer either waits for is waited for still, and the latest news
        // not heard yet is kept, with when it came.
        let newer = "excluded.report IS NOT NULL AND (report IS NULL OR excluded.at > at)";
        for (column, both) in [
            ("thread_id", "?2, by_thread"),
            ("by_thread", "thread_id, ?2"),
        ] {
            c.execute(
                &format!(
                    "INSERT INTO awaited_replies (thread_id, by_thread, awaited, report, at)
                     SELECT {both}, awaited, report, at FROM awaited_replies WHERE {column} = ?1
                     ON CONFLICT(thread_id, by_thread) DO UPDATE SET
                       awaited = MAX(awaited, excluded.awaited),
                       report = CASE WHEN {newer} THEN excluded.report ELSE report END,
                       at = CASE WHEN {newer} THEN excluded.at ELSE at END"
                ),
                params![gone, into],
            )?;
            c.execute(
                &format!("DELETE FROM awaited_replies WHERE {column} = ?1"),
                [gone],
            )?;
        }
        c.execute(
            "UPDATE OR REPLACE left_cut_off SET thread_id = ?2 WHERE thread_id = ?1",
            params![gone, into],
        )?;
        c.execute(
            "UPDATE retired_sessions SET thread_id = ?2 WHERE thread_id = ?1",
            params![gone, into],
        )?;
        // What came with it from another computer (that computer's rules) holds for it still.
        c.execute(
            "INSERT OR IGNORE INTO machine_starts (thread_id, data) SELECT ?2, data FROM machine_starts WHERE thread_id = ?1",
            params![gone, into],
        )?;
        // Which computer has its work is said of the thread, whichever row that is now.
        c.execute(
            "INSERT OR IGNORE INTO carried (thread_id, data) SELECT ?2, data FROM carried WHERE thread_id = ?1",
            params![gone, into],
        )?;
        for table in [
            "carried",
            "items",
            "team_members",
            "team_hushed",
            "team_jobs",
            "tool_lines",
            "told_notes",
            "reviews",
            "review_notes",
            "thread_context",
            "thread_steps",
            "pr_checks",
            "pr_links",
            "token_usage",
            "turn_stops",
            "waits",
            "sub_logs",
            "sub_log_items",
        ] {
            c.execute(&format!("DELETE FROM {table} WHERE thread_id = ?1"), [gone])?;
        }
        c.execute("DELETE FROM threads WHERE id = ?1", [gone])?;
        deleted::note(c, gone)
    }

    pub fn update_thread(&self, id: &str, f: impl FnOnce(&mut Thread)) -> Result<Option<Thread>> {
        let Some(mut t) = self.thread(id)? else {
            return Ok(None);
        };
        f(&mut t);
        self.save_thread(&t)?;
        Ok(Some(t))
    }

    /// Close the turns an earlier run left open (it quit or crashed mid-turn, or while a card was
    /// waiting): no session is behind them any more. Each thread goes back to idle and unread (the
    /// user hasn't seen how it ended); in its stored transcript, tool calls still running are
    /// marked failed, empty thoughts go, and a notice says the turn was cut short. Each is noted
    /// for the user to pick up (`interrupted_turns`), sub-agents apart: they report to their
    /// parents. Returns the threads closed. For launch, before any session starts.
    pub fn close_interrupted_turns(&self) -> Result<Vec<String>> {
        let open: Vec<(String, bool, bool)> = self.with(|c| {
            let mut st = c.prepare(
                "SELECT id, run_state = ?2, parent_id IS NOT NULL FROM threads WHERE run_state IN (?1, ?2)",
            )?;
            let rows = st.query_map(
                params![enum_str(&RunState::Working), enum_str(&RunState::NeedsYou)],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )?;
            whole(rows, "a thread")
        })?;
        let mut closed = Vec::with_capacity(open.len());
        for (id, waiting, sub_agent) in &open {
            // One that can't be read stays as it is: its turn can't be marked over, and would be
            // closed again at every launch.
            if let Err(e) = self.thread(id) {
                tracing::warn!("the turn {id} was in stays open: {}", unread::kind(&e));
                continue;
            }
            let rows = self.items_with_ids(id)?;
            // What a card was asking: the call still marked running as it went up.
            let asked = rows.iter().rev().find_map(|(_, i)| match i {
                Item::Tool {
                    status: ToolStatus::Running,
                    title,
                    detail,
                    ..
                } if *waiting => Some(crate::interrupted::asked_line(title, detail)),
                _ => None,
            });
            // With nothing stored, the history is still the agent's own (an imported thread):
            // a lone notice would hide it.
            if !rows.is_empty() {
                let mut t = Transcript::stored(rows);
                // Not under a newer schema: removing rows is refused there.
                if self.newer_schema.is_none() {
                    t.retain(|i| !matches!(i, Item::Reasoning { text } if text.trim().is_empty()));
                }
                for ix in 0..t.len() {
                    if matches!(
                        t[ix],
                        Item::Tool {
                            status: ToolStatus::Running,
                            ..
                        }
                    ) {
                        if let Some(Item::Tool { status, .. }) = t.get_mut(ix) {
                            *status = ToolStatus::Interrupted;
                        }
                    }
                }
                t.push(Item::Notice {
                    text: interrupted_by_quit(),
                });
                self.save_transcript(id, &mut t)?;
            }
            self.update_thread(id, |t| {
                t.run_state = RunState::Idle;
                t.last_seen_at = t.last_seen_at.min(t.updated_at - 1);
            })?;
            if !sub_agent {
                self.note_interrupted(id, *waiting, asked.as_deref(), now_ms())?;
            }
            closed.push(id.clone());
        }
        Ok(closed)
    }

    /// Agent session ids of Trek's own threads, archived ones included, of imported threads that
    /// went on here with another agent (a Codex thread continued in Claude Code runs a Claude
    /// session, which Claude Code's history then lists as one of its own), and the sessions
    /// threads left behind when a rewind or a fork moved them to another (`retire_session`).
    pub fn trek_native_ids(&self) -> Result<HashSet<String>> {
        self.with(|c| {
            let mut st = c.prepare(
                "SELECT native_id FROM threads WHERE native_id IS NOT NULL AND (source = 'trek' OR (source IN ('claude-code', 'codex', 'opencode') AND agent <> source)) UNION SELECT native_id FROM retired_sessions",
            )?;
            let rows = st.query_map([], |r| r.get::<_, String>(0))?;
            whole(rows, "an agent session's id")
        })
    }

    /// Sub-agent `child` of `parent` is at work, and its report goes to its parent in a message
    /// unless a call waiting for it takes it: kept so that a relaunch still tells the parent.
    pub fn await_report(&self, parent: &str, child: &str) -> Result<()> {
        self.with(|c| {
            c.execute("INSERT OR IGNORE INTO wakes (child_id, parent_id, report, created_at) VALUES (?1, ?2, NULL, ?3)", params![child, parent, now_ms()])?;
            Ok(())
        })
    }

    /// The report sub-agent `report.id` came back with, for `parent` to hear in a message.
    pub fn hold_report(&self, parent: &str, report: &crate::orchestrate::Report) -> Result<()> {
        let json = serde_json::to_string(report)?;
        self.with(|c| {
            c.execute(
                "INSERT INTO wakes (child_id, parent_id, report, created_at) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(child_id) DO UPDATE SET parent_id = excluded.parent_id, report = excluded.report",
                params![report.id, parent, json, now_ms()],
            )?;
            Ok(())
        })
    }

    /// How the turn of thread `report.id` that `by`'s agent waited for ended (`await_reply`), for
    /// that agent to hear in a message.
    pub fn hold_reply(&self, by: &str, report: &crate::orchestrate::Report) -> Result<()> {
        let json = serde_json::to_string(report)?;
        self.with(|c| {
            c.execute(
                "INSERT INTO awaited_replies (thread_id, by_thread, awaited, report, at) VALUES (?1, ?2, 0, ?3, ?4)
                 ON CONFLICT(thread_id, by_thread) DO UPDATE SET awaited = 0, report = excluded.report, at = excluded.at",
                params![report.id, by, json, now_ms()],
            )?;
            Ok(())
        })
    }

    /// `child`'s report reached `parent` (or never will: it was stopped from above).
    pub fn drop_report(&self, parent: &str, child: &str) -> Result<()> {
        self.with(|c| {
            c.execute(
                "DELETE FROM wakes WHERE child_id = ?1 AND parent_id = ?2",
                [child, parent],
            )?;
            c.execute(
                "UPDATE awaited_replies SET report = NULL WHERE thread_id = ?1 AND by_thread = ?2",
                [child, parent],
            )?;
            restart::drop_settled_replies(c)
        })
    }

    /// Every report a parent hasn't heard yet, oldest first: `(parent, child, report)`, the
    /// report `None` for a sub-agent that hadn't finished (when Trek quit, it was cut off). One
    /// that came and can't be read isn't to pass for that: it says so, without its title and model.
    pub fn held_reports(
        &self,
    ) -> Result<Vec<(String, String, Option<crate::orchestrate::Report>)>> {
        self.with(|c| {
            let mut st = c.prepare(
                "SELECT parent_id, child_id, report FROM (
                   SELECT parent_id, child_id, report, created_at, rowid AS n FROM wakes
                   UNION ALL
                   SELECT by_thread, thread_id, report, at, rowid FROM awaited_replies WHERE report IS NOT NULL
                 ) ORDER BY created_at, n",
            )?;
            let rows = st.query_map([], |r| {
                let report = match r.get_ref(2)? {
                    rusqlite::types::ValueRef::Null => None,
                    _ => Some(unread::json(r, 2)),
                };
                let (parent, child): (_, String) = (r.get(0)?, r.get(1)?);
                let unread = |_| crate::orchestrate::Report {
                    id: child.clone(),
                    title: String::new(),
                    model: String::new(),
                    outcome: crate::orchestrate::Outcome::Failed(REPORT_UNREAD.into()),
                    thread: None,
                };
                // By the thread's id now: another may have taken over its session since.
                let report = report.map(|report| crate::orchestrate::Report {
                    id: child.clone(),
                    ..report.unwrap_or_else(unread)
                });
                Ok((parent, child, report))
            })?;
            whole(rows, "a sub-agent's report")
        })
    }

    /// `thread` moved on from the agent session `native_id` (a rewind continues in a copy of it,
    /// say). The session stays in the agent's history; imports leave it out, as they do the
    /// sessions threads use.
    pub fn retire_session(&self, native_id: &str, thread_id: &str) -> Result<()> {
        self.with(|c| {
            c.execute(
                "INSERT OR REPLACE INTO retired_sessions (native_id, thread_id) VALUES (?1, ?2)",
                params![native_id, thread_id],
            )?;
            Ok(())
        })
    }

    /// Insert or refresh imported threads, in one transaction. Imported history arrives settled
    /// so it doesn't flood the Inbox. Sessions that aren't conversations are never added, and
    /// threads imported before a rule matched them are archived.
    /// The access level threads made for imported sessions start at from now on: the user's
    /// default for new threads. Resuming a session never runs it looser than a new thread would
    /// (whatever the session itself was run with: `bypassPermissions`, `approval_policy: never`).
    pub fn set_import_level(&self, level: HandHolding) {
        *lock(&self.import_level) = level;
    }

    pub fn upsert_imported(&self, found: &[ImportedThread]) -> Result<Vec<Upserted>> {
        let level = *lock(&self.import_level);
        let mut conn = lock(&self.conn);
        let tx = conn.transaction()?;
        let out = found
            .iter()
            .map(|imp| Self::upsert_one(&tx, imp, level, &self.levels))
            .collect::<rusqlite::Result<Vec<_>>>()?;
        tx.commit()?;
        Ok(out)
    }

    fn upsert_one(
        c: &Connection,
        imp: &ImportedThread,
        level: HandHolding,
        levels: &levels::Levels,
    ) -> rusqlite::Result<Upserted> {
        let mut out = Upserted::default();
        let existing = c
            .query_row(
                &format!(
                    "SELECT {} FROM threads WHERE source = ?1 AND native_id = ?2",
                    Self::THREAD_COLS
                ),
                params![imp.source.key(), imp.native_id],
                Self::row_to_thread,
            )
            .optional();
        // The session's own row can't be read: it stays, and the other sessions come in.
        if existing.as_ref().is_err_and(unread::is_of_a_value) {
            return Ok(out);
        }
        let Some(mut t) = existing? else {
            if imp.skip.is_none() {
                Self::save_thread_in(c, &levels.write(&Self::new_imported(c, imp, level)?))?;
                out.added = true;
            }
            out.left_out = imp.skip.is_some();
            return Ok(out);
        };
        if t.import_hidden.as_deref() == Some(crate::import::REMOVED) {
            return Ok(out);
        }
        let before = t.clone();
        match imp.skip {
            // Threads the user kept (pinned, continued in Trek, or shown anyway) stay where they are.
            Some(rule)
                if t.archived_at.is_none()
                    && t.pinned_at.is_none()
                    && !t.import_kept
                    && !Self::has_items_in(c, &t.id)? =>
            {
                t.archived_at = Some(now_ms());
                t.import_hidden = Some(rule.key().to_string());
                out.hidden = true;
            }
            // Archived earlier for another reason (its session was missing): record this one.
            Some(rule) if t.import_hidden.is_some() => {
                t.import_hidden = Some(rule.key().to_string())
            }
            None if t.import_hidden.is_some() => {
                t.archived_at = None;
                t.import_hidden = None;
                out.restored = true;
            }
            _ => {}
        }
        out.left_out = imp.skip.is_some() && t.archived_at.is_some() && t.import_hidden.is_some();
        // Automatic titles follow the source; a title the user typed in Trek stays. With no
        // record of what an earlier import called it, the current title is kept too.
        let previous = t.imported_title.as_deref().or(imp.legacy_title.as_deref());
        if previous.is_some_and(|p| p == t.title) && t.title != imp.title {
            t.title = imp.title.clone();
            out.retitled = true;
        }
        t.imported_title = Some(imp.title.clone());
        // OpenCode can move a session to another folder, and then opens it only there. Continued
        // or moved in Trek, the thread's folder is Trek's to say.
        if imp.source == ThreadSource::OpenCode
            && t.cwd != imp.cwd
            && t.worktree.is_none()
            && imp.cwd.as_deref().is_some_and(Path::exists)
            && !Self::has_items_in(c, &t.id)?
        {
            let (project, worktree) = Self::imported_place(c, imp)?;
            t.cwd = imp.cwd.clone();
            t.project_id = project;
            t.worktree = worktree;
        }
        // Earlier imports kept OpenCode's model as its raw JSON, which no agent understands.
        if t.model.as_deref().is_some_and(|m| m.starts_with('{')) {
            t.model = imp.model.clone();
        }
        if t.updated_at < imp.updated_at {
            // Activity that happened outside Trek isn't "unread" here.
            if t.last_seen_at >= t.updated_at {
                t.last_seen_at = imp.updated_at;
            }
            t.updated_at = imp.updated_at;
        } else if t.updated_at > imp.updated_at && !Self::has_items_in(c, &t.id)? {
            // Until it's continued here, only imports set its time, and earlier ones went by
            // the session file's modified time, which the agent bumps long after the last message.
            t.updated_at = imp.updated_at;
        }
        if t != before {
            Self::save_thread_in(c, &t)?;
        }
        Ok(out)
    }

    /// The project an imported session is filed under, and the adopted worktree it works in.
    fn imported_place(
        c: &Connection,
        imp: &ImportedThread,
    ) -> rusqlite::Result<(Option<String>, Option<Worktree>)> {
        // In a worktree brought in from another app: its repository's project, not one per folder.
        let adopted = imp
            .cwd
            .as_deref()
            .map(|p| adopted::holding(c, p))
            .transpose()?
            .flatten();
        let project = match &adopted {
            Some(a) => Some(project_in(c, &a.project)?),
            None => imp
                .cwd
                .as_deref()
                .filter(|p| p.exists())
                .map(|p| project_in(c, p))
                .transpose()?,
        };
        Ok((project.map(|p| p.id), adopted.map(|a| a.worktree())))
    }

    fn new_imported(
        c: &Connection,
        imp: &ImportedThread,
        level: HandHolding,
    ) -> rusqlite::Result<Thread> {
        let (project_id, worktree) = Self::imported_place(c, imp)?;
        Ok(Thread {
            id: uuid::Uuid::now_v7().to_string(),
            project_id,
            title: imp.title.clone(),
            agent: imp.source.agent().unwrap_or(AgentId::ClaudeCode),
            model: imp.model.clone(),
            effort: imp.effort.unwrap_or_default(),
            hand_holding: level,
            source: imp.source,
            native_id: Some(imp.native_id.clone()),
            cwd: imp.cwd.clone(),
            branch: imp.branch.clone(),
            created_at: imp.created_at,
            updated_at: imp.updated_at,
            last_seen_at: imp.updated_at,
            settled_at: Some(imp.updated_at),
            pinned_at: None,
            snoozed_until: None,
            archived_at: None,
            run_state: RunState::Idle,
            additions: imp.additions,
            deletions: imp.deletions,
            side_of: None,
            never_settle: false,
            imported_title: Some(imp.title.clone()),
            import_hidden: None,
            import_kept: false,
            worktree,
            native_at: None,
            reopen: None,
            paused: None,
            parent_id: None,
            started_by: None,
            continued_from: None,
            notify_starter: false,
            editor_chat: false,
            for_board: false,
            account: None,
            from_muse: false,
            kept_from_muse: false,
            muse_allowed: false,
        })
    }

    /// Account `id` is gone, and the sessions in its folder with it: its threads, archived ones
    /// too, go back to the user's normal login and pick up from a recap.
    pub fn forget_account(&self, id: &str) -> Result<()> {
        self.with(|c| {
            c.execute(
                "UPDATE threads SET account = NULL, native_id = NULL, native_at = NULL, reopen = NULL WHERE account = ?1",
                [id],
            )
            .map(|_| ())
        })
    }

    /// Native ids of `source`'s imported threads the sidebar shows or an import archived: the
    /// ones every import revisits, however old.
    pub fn imported_native_ids(&self, source: ThreadSource) -> Result<HashSet<String>> {
        self.with(|c| {
            let mut st = c.prepare(
                "SELECT native_id FROM threads WHERE source = ?1 AND native_id IS NOT NULL AND (archived_at IS NULL OR (import_hidden IS NOT NULL AND import_hidden != ?2))",
            )?;
            let rows = st.query_map(params![source.key(), crate::import::REMOVED], |r| {
                r.get::<_, String>(0)
            })?;
            whole(rows, "an agent session's id")
        })
    }

    /// Show a session the import left out after all: its thread is added, or brought back if an
    /// import archived it, and later imports leave it in the sidebar.
    pub fn keep_imported(&self, imp: &ImportedThread) -> Result<Thread> {
        let level = *lock(&self.import_level);
        let mut conn = lock(&self.conn);
        let tx = conn.transaction()?;
        let existing = tx
            .query_row(
                &format!(
                    "SELECT {} FROM threads WHERE source = ?1 AND native_id = ?2",
                    Self::THREAD_COLS
                ),
                params![imp.source.key(), imp.native_id],
                Self::row_to_thread,
            )
            .optional()?;
        let mut t = match existing {
            Some(t) => t,
            None => {
                let t = Self::new_imported(&tx, imp, level)?;
                self.levels.write(&t);
                t
            }
        };
        if t.import_hidden.take().is_some() {
            t.archived_at = None;
        }
        t.import_kept = true;
        Self::save_thread_in(&tx, &t)?;
        tx.commit()?;
        Ok(self.levels.read(t))
    }

    /// Archive imported threads of `source` whose session is no longer in the agent's history
    /// (`known`), unless the user kept them: pinned, or continued here so Trek has the transcript.
    pub fn hide_missing(&self, source: ThreadSource, known: &HashSet<String>) -> Result<usize> {
        if source == ThreadSource::Trek {
            return Ok(0);
        }
        let mut conn = lock(&self.conn);
        let tx = conn.transaction()?;
        let candidates: Vec<(String, String)> = {
            let mut st = tx.prepare(
                "SELECT id, native_id FROM threads
                 WHERE source = ?1 AND native_id IS NOT NULL AND archived_at IS NULL AND pinned_at IS NULL
                   AND NOT EXISTS (SELECT 1 FROM items WHERE items.thread_id = threads.id)",
            )?;
            let rows = st.query_map([source.key()], |r| Ok((r.get(0)?, r.get(1)?)))?;
            whole(rows, "an imported thread")?
        };
        let now = now_ms();
        let mut hidden = 0;
        for (id, _) in candidates
            .iter()
            .filter(|(_, native)| !known.contains(native))
        {
            hidden += tx.execute(
                "UPDATE threads SET archived_at = ?2, import_hidden = ?3 WHERE id = ?1",
                params![id, now, crate::import::DELETED],
            )?;
        }
        tx.commit()?;
        Ok(hidden)
    }

    fn has_items_in(c: &Connection, thread_id: &str) -> rusqlite::Result<bool> {
        c.query_row(
            "SELECT EXISTS (SELECT 1 FROM items WHERE thread_id = ?1)",
            [thread_id],
            |r| r.get(0),
        )
    }

    /// Remove a thread, its side chats, its sub-agents and their transcripts from Trek's database. The agent
    /// sessions they ran stay in the agents' own history; they're retired, so no import brings
    /// the conversation back.
    pub fn delete_thread(&self, id: &str) -> Result<()> {
        let mut conn = lock(&self.conn);
        let tx = conn.transaction()?;
        // The thread, its side chats and its sub-agents, theirs too, all the way down.
        let ids = family_ids(&tx, id)?;
        deleted::threads(&tx, &ids)?;
        tx.commit()?;
        self.forget_threads(&ids);
        Ok(())
    }

    /// Side chats left without their thread: ones started from a draft (`side_of = "draft"`) in
    /// an earlier run, which nothing can reopen, and any whose thread was deleted; and sub-agents
    /// whose parent was (nothing shows them any more). Removed like
    /// `delete_thread` removes them; returns them, for their file checkpoints. For launch, before
    /// any side chat opens. Not one whose thread only can't be found, as when its row is damaged,
    /// nor one with something in it that can't be read.
    pub fn drop_orphan_side_chats(&self) -> Result<Vec<(Thread, Vec<Checkpoint>)>> {
        let orphans: Vec<Thread> = self.with(|c| {
            let mut st = c.prepare(&format!(
                "SELECT {}, rowid AS row FROM threads WHERE side_of = 'draft'
                   OR (side_of IN {DELETED} AND NOT EXISTS (SELECT 1 FROM threads o WHERE o.id = threads.side_of))
                   OR (parent_id IN {DELETED} AND NOT EXISTS (SELECT 1 FROM threads o WHERE o.id = threads.parent_id))",
                Self::THREAD_COLS
            ))?;
            self.readable_threads(st.query([])?)
        })?;
        let mut out = Vec::with_capacity(orphans.len());
        let mut seen = HashSet::new();
        for t in orphans {
            // The orphan's side chats and sub-agents go with it; their checkpoints are returned
            // too, or their refs in the user's repos would outlive every row that names them.
            let root = t.id.clone();
            let family = self.with(|c| family_ids(c, &root))?;
            let others: Result<Vec<_>> = (family.iter().filter(|id| **id != root))
                .map(|id| self.thread(id))
                .collect();
            let Ok(others) = others else { continue };
            let mut members = vec![t];
            members.extend(others.into_iter().flatten());
            let mut batch = Vec::with_capacity(members.len());
            for m in members {
                if seen.insert(m.id.clone()) {
                    let checkpoints = self.checkpoints(&m.id)?;
                    batch.push((m, checkpoints));
                }
            }
            self.delete_thread(&root)?;
            out.extend(batch);
        }
        Ok(out)
    }

    pub fn rename_project(&self, id: &str, name: &str) -> Result<()> {
        self.with(|c| {
            c.execute(
                "UPDATE projects SET name = ?2 WHERE id = ?1",
                params![id, name],
            )?;
            Ok(())
        })
    }

    /// Archive every thread of a project (used when the project is removed from Trek).
    pub fn archive_project_threads(&self, project_id: &str) -> Result<usize> {
        self.with(|c| {
            c.execute(
                "UPDATE threads SET archived_at = ?2 WHERE project_id = ?1 AND archived_at IS NULL",
                params![project_id, now_ms()],
            )
        })
    }

    // ---- items ----

    pub fn items(&self, thread_id: &str) -> Result<Vec<Item>> {
        Ok(self
            .items_with_ids(thread_id)?
            .into_iter()
            .map(|(_, item)| item)
            .collect())
    }

    /// The last `most` items of the transcript, in order: the end of a long one without the rest.
    pub fn last_items(&self, thread_id: &str, most: usize) -> Result<Vec<Item>> {
        self.with(|c| {
            let mut st = c.prepare_cached(
                "SELECT data FROM items WHERE thread_id = ?1 ORDER BY seq DESC LIMIT ?2",
            )?;
            let rows = st.query_map(params![thread_id, most as i64], |r| r.get::<_, String>(0))?;
            let mut items: Vec<Item> = rows
                .filter_map(|r| r.ok())
                .filter_map(|data| serde_json::from_str(&data).ok())
                .collect();
            items.reverse();
            Ok(items)
        })
    }

    /// The transcript with each item's stable id, in order.
    pub fn items_with_ids(&self, thread_id: &str) -> Result<Vec<(String, Item)>> {
        self.with(|c| {
            let mut st = c.prepare_cached(
                "SELECT id, data, pk AS row FROM items WHERE thread_id = ?1 ORDER BY seq",
            )?;
            self.readable(st.query([thread_id])?, "items", Lost::Message, |r| {
                Ok((r.get(0)?, unread::json(r, 1)?))
            })
        })
    }

    /// Add items after the last one, under the given ids.
    pub fn append_items<'a>(
        &self,
        thread_id: &str,
        items: impl IntoIterator<Item = (&'a str, &'a Item)>,
    ) -> Result<()> {
        let mut conn = lock(&self.conn);
        let tx = conn.transaction()?;
        append_rows(&tx, thread_id, items)?;
        tx.commit()?;
        Ok(())
    }

    /// Save the new rows of `arrived`, what was said in a thread whose stored history isn't in
    /// memory, after that history. Its log gets them when the whole transcript is next recorded:
    /// from these rows alone it would take the rest for taken back.
    pub fn append_arrived(&self, thread_id: &str, arrived: &mut Transcript) -> Result<()> {
        let changes = arrived.changes();
        for (id, item) in &changes.changed {
            self.update_item(id, item)?;
        }
        if !changes.appended.is_empty() {
            self.append_items(thread_id, changes.appended)?;
        }
        arrived.mark_saved();
        Ok(())
    }

    /// Rewrite one item. False if there's no row with that id.
    pub fn update_item(&self, id: &str, item: &Item) -> Result<bool> {
        self.with(|c| Ok(update_row(c, id, item)? > 0))
    }

    /// Delete items by id; returns how many rows went.
    pub fn delete_items(&self, ids: &[String]) -> Result<usize> {
        self.may_remove_items()?;
        let mut conn = lock(&self.conn);
        let tx = conn.transaction()?;
        let n = delete_rows(&tx, ids)?;
        tx.commit()?;
        Ok(n)
    }

    /// Put `rows` in place of a thread's items, if those are still exactly the ones in `had` (a row
    /// that couldn't be read, or one added since, is never dropped). False when they aren't.
    pub fn replace_items(
        &self,
        thread_id: &str,
        had: &HashSet<String>,
        rows: &[(String, Item)],
    ) -> Result<bool> {
        self.may_remove_items()?;
        let mut conn = lock(&self.conn);
        let tx = conn.transaction()?;
        let now: HashSet<String> = tx
            .prepare_cached("SELECT id FROM items WHERE thread_id = ?1")?
            .query_map([thread_id], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        if now != *had {
            return Ok(false);
        }
        tx.execute("DELETE FROM items WHERE thread_id = ?1", [thread_id])?;
        append_rows(&tx, thread_id, rows.iter().map(|(id, i)| (id.as_str(), i)))?;
        tx.commit()?;
        Ok(true)
    }

    /// Keep the first `len` items of a thread (as `items` lists them); returns how many rows went.
    /// Rows `items` leaves out (unreadable) before the cut stay.
    pub fn truncate_items(&self, thread_id: &str, len: usize) -> Result<usize> {
        self.may_remove_items()?;
        self.with(|c| {
            let mut st =
                c.prepare_cached("SELECT seq, data FROM items WHERE thread_id = ?1 ORDER BY seq")?;
            let rows = st.query_map([thread_id], |r| {
                Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
            })?;
            let mut known = rows
                .filter_map(|r| r.ok())
                .filter(|(_, data)| serde_json::from_str::<Item>(data).is_ok());
            let cut = known.nth(len).map(|(seq, _)| seq);
            match cut {
                Some(seq) => c.execute(
                    "DELETE FROM items WHERE thread_id = ?1 AND seq >= ?2",
                    params![thread_id, seq],
                ),
                None => Ok(0),
            }
        })
    }

    /// Delete everything after the item with this id (it stays); returns how many rows went.
    /// The basis for editing a message, retrying a turn or forking from a point.
    pub fn truncate_after(&self, thread_id: &str, id: &str) -> Result<usize> {
        self.may_remove_items()?;
        let removed = self.with(|c| {
            let seq: Option<i64> = c
                .query_row(
                    "SELECT seq FROM items WHERE thread_id = ?1 AND id = ?2",
                    params![thread_id, id],
                    |r| r.get(0),
                )
                .optional()?;
            seq.map(|seq| {
                c.execute(
                    "DELETE FROM items WHERE thread_id = ?1 AND seq > ?2",
                    params![thread_id, seq],
                )
            })
            .transpose()
        })?;
        removed.ok_or_else(|| anyhow::anyhow!("no item {id} in thread {thread_id}"))
    }

    /// Delete a thread's whole transcript.
    pub fn clear_items(&self, thread_id: &str) -> Result<usize> {
        self.may_remove_items()?;
        let n = self.with(|c| c.execute("DELETE FROM items WHERE thread_id = ?1", [thread_id]))?;
        if let Some(logs) = &self.logs {
            lock(logs).forget(thread_id);
        }
        Ok(n)
    }

    // ---- transcript logs (`session_log`) ----

    /// Drop what's kept in memory of a thread's log (`session_log::Logs::close`).
    pub fn close_transcript_log(&self, thread_id: &str) {
        if let Some(logs) = &self.logs {
            lock(logs).close(thread_id);
        }
    }

    /// Where `thread_id`'s transcript log is, and how many lines it has. `None` in memory.
    pub fn transcript_log(&self, thread_id: &str) -> Option<(PathBuf, u64)> {
        let logs = self.logs.as_ref()?;
        let mut logs = lock(logs);
        let lines = logs.lines(thread_id);
        Some((logs.path(thread_id), lines))
    }

    /// Bring `thread_id`'s transcript log up to date with `transcript` (a live one, saved first
    /// so nothing is pending), or with its stored rows when `None`. `flush`: nothing is in
    /// progress, so a last message or a running tool call is written as it stands. Returns the
    /// log's path and line count; `None` in memory.
    pub fn sync_log(
        &self,
        thread_id: &str,
        transcript: Option<&Transcript>,
        flush: bool,
    ) -> Result<Option<(PathBuf, u64)>> {
        let Some(logs) = &self.logs else {
            return Ok(None);
        };
        let stored;
        let rows: Vec<crate::session_log::Row> = match transcript {
            Some(t) => t.ids().iter().map(String::as_str).zip(t.iter()).collect(),
            None => {
                stored = self.items_with_ids(thread_id)?;
                stored
                    .iter()
                    .map(|(id, item)| (id.as_str(), item))
                    .collect()
            }
        };
        let mut logs = lock(logs);
        let path = logs.record(thread_id, &rows, Default::default(), flush)?;
        Ok(Some((path, logs.lines(thread_id))))
    }

    // ---- checkpoints ----

    /// Record the file checkpoint taken as message `item_id` of `thread_id` was sent.
    pub fn add_checkpoint(
        &self,
        thread_id: &str,
        item_id: &str,
        repo: &Path,
        sha: &str,
    ) -> Result<()> {
        self.with(|c| {
            c.execute(
                "INSERT OR REPLACE INTO checkpoints (thread_id, item_id, repo, sha, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![thread_id, item_id, repo.display().to_string(), sha, now_ms()],
            )?;
            Ok(())
        })
    }

    /// Every open review (Keep / Undo) as the app saved it: (thread, its data).
    pub fn reviews(&self) -> Result<Vec<(String, String)>> {
        self.with(|c| {
            let mut st = c.prepare("SELECT thread_id, data FROM reviews")?;
            let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
            whole(rows, "a review")
        })
    }

    /// Keep `thread_id`'s review (`data`, the app's own), or forget it with `None`.
    pub fn set_review(&self, thread_id: &str, data: Option<&str>) -> Result<()> {
        self.with(|c| {
            match data {
                Some(d) => c.execute(
                    "INSERT OR REPLACE INTO reviews (thread_id, data) VALUES (?1, ?2)",
                    params![thread_id, d],
                )?,
                None => c.execute("DELETE FROM reviews WHERE thread_id = ?1", [thread_id])?,
            };
            Ok(())
        })
    }

    /// Every thread's review notes (line comments not sent yet, files marked viewed) as the app
    /// saved them: (its key, a thread or a folder; its data). What can't be read is there too,
    /// empty; what was put aside (`put_notes_aside`) isn't.
    pub fn review_notes(&self) -> Result<Vec<(String, String)>> {
        self.with(|c| {
            let mut st = c.prepare("SELECT thread_id, data, rowid AS row FROM review_notes")?;
            let mut all = self.readable(st.query([])?, "review_notes", Lost::Comments, |r| {
                Ok((r.get::<_, String>(0)?, unread::or_empty(r, 1)?))
            })?;
            all.retain(|(key, _)| own_key(key) == key);
            Ok(all)
        })
    }

    /// `key`'s review notes aren't what the app saves, so they aren't shown.
    pub fn notes_left_out(&self, key: &str) -> Result<()> {
        let row = self.with(|c| {
            c.query_row(
                "SELECT rowid FROM review_notes WHERE thread_id = ?1",
                [key],
                |r| r.get(0),
            )
        })?;
        let why = "they aren't what Trek saves";
        self.left_out(Lost::Comments, "review_notes", row, why);
        Ok(())
    }

    /// Keep `key`'s review notes, which can't be read, under a key of their own: new ones are about
    /// to be saved under theirs.
    pub fn put_notes_aside(&self, key: &str) -> Result<()> {
        self.with(|c| {
            c.execute(
                "UPDATE review_notes SET thread_id = ?2 WHERE thread_id = ?1",
                [key, &spare_key(key)],
            )
        })?;
        Ok(())
    }

    /// Keep `key`'s review notes (`data`, the app's own), or forget them with `None`.
    pub fn set_review_notes(&self, key: &str, data: Option<&str>) -> Result<()> {
        self.with(|c| {
            match data {
                Some(d) => c.execute(
                    "INSERT OR REPLACE INTO review_notes (thread_id, data) VALUES (?1, ?2)",
                    params![key, d],
                )?,
                None => c.execute("DELETE FROM review_notes WHERE thread_id = ?1", [key])?,
            };
            Ok(())
        })
    }

    /// Threads another computer's agent started here, with what came with each (the app's own
    /// data: how deep in that agent's chain of started threads, and that computer's rules). Kept
    /// when the thread is deleted: threads it started or handed off to still hold to them. What
    /// can't be read is there too, empty: the thread isn't to pass for one started here.
    pub fn machine_starts(&self) -> Result<Vec<(String, String)>> {
        self.with(|c| {
            let mut st = c.prepare("SELECT thread_id, data FROM machine_starts")?;
            let rows = st.query_map([], |r| Ok((r.get(0)?, unread::or_empty(r, 1)?)))?;
            whole(rows, "what came with a thread")
        })
    }

    /// What came with thread `thread_id` from another computer's agent, if anything did.
    pub fn machine_start(&self, thread_id: &str) -> Result<Option<String>> {
        self.with(|c| {
            Ok(c.query_row(
                "SELECT data FROM machine_starts WHERE thread_id = ?1",
                [thread_id],
                |r| unread::or_empty(r, 0),
            )
            .optional()?)
        })
    }

    /// Keep what came with thread `thread_id` from another computer's agent (`data`, the app's
    /// own), or forget it with `None`.
    pub fn set_machine_start(&self, thread_id: &str, data: Option<&str>) -> Result<()> {
        self.with(|c| {
            match data {
                Some(d) => c.execute(
                    "INSERT OR REPLACE INTO machine_starts (thread_id, data) VALUES (?1, ?2)",
                    params![thread_id, d],
                )?,
                None => c.execute(
                    "DELETE FROM machine_starts WHERE thread_id = ?1",
                    [thread_id],
                )?,
            };
            Ok(())
        })
    }

    /// Which computer has a thread's work, by thread, for those carried to another computer or
    /// from one (the app's own data). One that can't be read comes empty: that thread is still
    /// not to be worked on as if nothing were known of it.
    pub fn carried(&self) -> Result<Vec<(String, String)>> {
        self.with(|c| {
            let mut st = c.prepare("SELECT thread_id, data FROM carried")?;
            let rows = st.query_map([], |r| Ok((r.get(0)?, unread::or_empty(r, 1)?)))?;
            whole(rows, "which computer has a thread")
        })
    }

    /// Keep which computer has thread `thread_id`'s work, or forget it with `None`. It's on the
    /// disk when this returns: another computer acts on it, so losing power mustn't undo it.
    pub fn set_carried(&self, thread_id: &str, data: Option<&str>) -> Result<()> {
        self.set_carried_all(&[(thread_id, data)])
    }

    /// `set_carried` of several: all of them, or none.
    pub fn set_carried_all(&self, rows: &[(&str, Option<&str>)]) -> Result<()> {
        self.for_certain(|c| {
            let all = c.unchecked_transaction()?;
            for (id, data) in rows {
                match data {
                    Some(d) => all.execute(
                        "INSERT OR REPLACE INTO carried (thread_id, data) VALUES (?1, ?2)",
                        params![id, d],
                    )?,
                    None => all.execute("DELETE FROM carried WHERE thread_id = ?1", [id])?,
                };
            }
            all.commit()?;
            Ok(rows.len())
        })
    }

    /// Where bots' schedules are that went to another computer or came from one, by
    /// `bots::away::Key`. One that can't be read comes empty: its key still says whose it is.
    pub fn schedules(&self) -> Result<Vec<(String, String)>> {
        self.with(|c| {
            let mut st = c.prepare("SELECT key, data FROM schedules")?;
            let rows = st.query_map([], |r| Ok((r.get(0)?, unread::or_empty(r, 1)?)))?;
            whole(rows, "where a schedule is")
        })
    }

    /// Keep where a schedule is, or forget it with `None`. On the disk when this returns, as for
    /// `set_carried`: a run that's written down only halfway could happen twice.
    pub fn set_schedule(&self, key: &str, data: Option<&str>) -> Result<()> {
        self.for_certain(|c| match data {
            Some(d) => c.execute(
                "INSERT OR REPLACE INTO schedules (key, data) VALUES (?1, ?2)",
                params![key, d],
            ),
            None => c.execute("DELETE FROM schedules WHERE key = ?1", [key]),
        })
    }

    /// Do `write`, on the disk by the time this returns.
    fn for_certain(
        &self,
        write: impl FnOnce(&Connection) -> rusqlite::Result<usize>,
    ) -> Result<()> {
        self.with(|c| {
            c.execute_batch("PRAGMA synchronous = FULL; PRAGMA fullfsync = ON;")?;
            let kept = write(c);
            let _ = c.execute_batch("PRAGMA fullfsync = OFF; PRAGMA synchronous = NORMAL;");
            kept.map(drop)
        })
    }

    /// The editor's chat tabs as last left in folder `root` (the app's own data).
    pub fn ide_chats(&self, root: &str) -> Result<Option<String>> {
        self.with(|c| {
            c.query_row("SELECT data FROM ide_chats WHERE root = ?1", [root], |r| {
                r.get(0)
            })
            .optional()
        })
    }

    pub fn set_ide_chats(&self, root: &str, data: &str) -> Result<()> {
        self.with(|c| {
            c.execute(
                "INSERT OR REPLACE INTO ide_chats (root, data) VALUES (?1, ?2)",
                params![root, data],
            )?;
            Ok(())
        })
    }

    /// The project notes (`SessionConfig::instructions`) the agent of `thread_id` was last given
    /// in a message: what a session that resumes has been told already.
    pub fn told_notes(&self, thread_id: &str) -> Result<Option<String>> {
        self.with(|c| {
            c.query_row(
                "SELECT notes FROM told_notes WHERE thread_id = ?1",
                [thread_id],
                |r| r.get(0),
            )
            .optional()
        })
    }

    /// Record that `thread_id`'s agent was given `notes`.
    pub fn set_told_notes(&self, thread_id: &str, notes: &str) -> Result<()> {
        self.with(|c| {
            c.execute(
                "INSERT OR REPLACE INTO told_notes (thread_id, notes) VALUES (?1, ?2)",
                params![thread_id, notes],
            )?;
            Ok(())
        })
    }

    /// Record the lines tool call `tool_id` added and removed (`None`: it changed nothing).
    pub fn set_tool_lines(
        &self,
        thread_id: &str,
        tool_id: &str,
        lines: Option<(u32, u32)>,
    ) -> Result<()> {
        self.with(|c| {
            match lines {
                Some((added, removed)) => c.execute(
                    "INSERT OR REPLACE INTO tool_lines (thread_id, tool_id, added, removed) VALUES (?1, ?2, ?3, ?4)",
                    params![thread_id, tool_id, added, removed],
                )?,
                None => c.execute("DELETE FROM tool_lines WHERE thread_id = ?1 AND tool_id = ?2", params![thread_id, tool_id])?,
            };
            Ok(())
        })
    }

    /// Lines each of a thread's tool calls added and removed, by call id.
    pub fn tool_lines(&self, thread_id: &str) -> Result<HashMap<String, (u32, u32)>> {
        self.with(|c| {
            let mut st = c.prepare_cached(
                "SELECT tool_id, added, removed FROM tool_lines WHERE thread_id = ?1",
            )?;
            let rows = st.query_map([thread_id], |r| {
                Ok((r.get::<_, String>(0)?, (r.get(1)?, r.get(2)?)))
            })?;
            whole(rows, "a tool's lines")
        })
    }

    /// The checkpoint taken as message `item_id` was sent, if there is one.
    pub fn checkpoint(&self, thread_id: &str, item_id: &str) -> Result<Option<Checkpoint>> {
        self.with(|c| {
            c.query_row(
                "SELECT item_id, repo, sha, created_at FROM checkpoints WHERE thread_id = ?1 AND item_id = ?2",
                params![thread_id, item_id],
                Checkpoint::from_row,
            )
            .optional()
        })
    }

    /// A thread's checkpoints, oldest first.
    pub fn checkpoints(&self, thread_id: &str) -> Result<Vec<Checkpoint>> {
        self.with(|c| {
            let mut st = c.prepare_cached("SELECT item_id, repo, sha, created_at FROM checkpoints WHERE thread_id = ?1 ORDER BY created_at, item_id")?;
            let rows = st.query_map([thread_id], Checkpoint::from_row)?;
            whole(rows, "a checkpoint")
        })
    }

    /// Checkpoints of threads archived or settled before `before` (pinned ones aside), and of
    /// threads that were deleted, by thread.
    pub fn stale_checkpoints(&self, before: i64) -> Result<Vec<(String, Vec<Checkpoint>)>> {
        let threads: Vec<String> = self.with(|c| {
            let mut st = c.prepare(&format!(
                "SELECT DISTINCT k.thread_id FROM checkpoints k LEFT JOIN threads t ON t.id = k.thread_id
                 WHERE (t.id IS NULL AND k.thread_id IN {DELETED}) OR t.archived_at < ?1 OR (t.settled_at < ?1 AND t.pinned_at IS NULL AND t.archived_at IS NULL)"
            ))?;
            let rows = st.query_map([before], |r| r.get(0))?;
            whole(rows, "a checkpoint")
        })?;
        threads
            .into_iter()
            .map(|t| Ok((t.clone(), self.checkpoints(&t)?)))
            .collect()
    }

    /// Forget checkpoints by message.
    pub fn delete_checkpoints(&self, thread_id: &str, item_ids: &[String]) -> Result<usize> {
        let mut conn = lock(&self.conn);
        let tx = conn.transaction()?;
        let mut n = 0;
        for id in item_ids {
            n += tx.execute(
                "DELETE FROM checkpoints WHERE thread_id = ?1 AND item_id = ?2",
                params![thread_id, id],
            )?;
        }
        tx.commit()?;
        Ok(n)
    }

    /// Write what changed in a live transcript since its last save, in one transaction, and mark
    /// it saved. Nothing is written when nothing changed. Returns true when the new rows were too
    /// much text to index on the spot (an imported transcript's first save): they're searchable
    /// once `backfill_search` has run.
    pub fn save_transcript(&self, thread_id: &str, transcript: &mut Transcript) -> Result<bool> {
        let changes = transcript.changes();
        if changes.is_empty() {
            return Ok(false);
        }
        if !changes.removed.is_empty() {
            self.may_remove_items()?;
        }
        let defer = search::defer_indexing(changes.appended.iter().map(|(_, item)| *item));
        {
            let mut conn = lock(&self.conn);
            let tx = conn.transaction()?;
            delete_rows(&tx, changes.removed)?;
            for (id, item) in &changes.changed {
                update_row(&tx, id, item)?;
            }
            if defer {
                search::append_unindexed(&tx, thread_id, changes.appended.iter().copied())?;
            } else {
                append_rows(&tx, thread_id, changes.appended.iter().copied())?;
            }
            tx.commit()?;
        }
        if let Some(logs) = &self.logs {
            let appended: Vec<&str> = changes.appended.iter().map(|(id, _)| *id).collect();
            let changed: Vec<&str> = changes.changed.iter().map(|(id, _)| *id).collect();
            let rows: Vec<crate::session_log::Row> = transcript
                .ids()
                .iter()
                .map(String::as_str)
                .zip(transcript.iter())
                .collect();
            let delta = crate::session_log::Delta {
                appended: &appended,
                changed: &changed,
                removed: changes.removed,
            };
            // The log follows the store; a log that can't be written doesn't fail the save.
            if let Err(e) = lock(logs).record(thread_id, &rows, delta, false) {
                tracing::warn!("transcript log for {thread_id}: {e}");
            }
        }
        transcript.mark_saved();
        Ok(defer)
    }
}

/// Insert rows after a thread's last one. Returns the first and last new `pk`.
fn append_rows<'a>(
    c: &Connection,
    thread_id: &str,
    items: impl IntoIterator<Item = (&'a str, &'a Item)>,
) -> rusqlite::Result<Option<(i64, i64)>> {
    let mut seq: i64 = c.query_row(
        "SELECT COALESCE(MAX(seq), -1) + 1 FROM items WHERE thread_id = ?1",
        [thread_id],
        |r| r.get(0),
    )?;
    let mut st = c.prepare_cached(
        "INSERT INTO items (id, thread_id, seq, data, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
    )?;
    let now = now_ms();
    let mut pks = None;
    for (id, item) in items {
        st.execute(params![
            id,
            thread_id,
            seq,
            serde_json::to_string(item).unwrap_or_default(),
            now
        ])?;
        let pk = c.last_insert_rowid();
        pks = Some((pks.map_or(pk, |(first, _)| first), pk));
        seq += 1;
    }
    Ok(pks)
}

fn update_row(c: &Connection, id: &str, item: &Item) -> rusqlite::Result<usize> {
    c.prepare_cached("UPDATE items SET data = ?2 WHERE id = ?1")?
        .execute(params![id, serde_json::to_string(item).unwrap_or_default()])
}

fn delete_rows(c: &Connection, ids: &[String]) -> rusqlite::Result<usize> {
    let mut st = c.prepare_cached("DELETE FROM items WHERE id = ?1")?;
    let mut n = 0;
    for id in ids {
        n += st.execute([id])?;
    }
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn thread() -> Thread {
        let s = Store::in_memory().unwrap();
        s.create_thread(
            None,
            AgentId::ClaudeCode,
            None,
            Effort::High,
            HandHolding::Auto,
        )
        .unwrap()
    }

    #[test]
    fn a_project_s_label_opens_with_the_name_the_user_gave_it() {
        let mut p = Project {
            id: "p".into(),
            path: "/work/trek-api".into(),
            name: "My API".into(),
            updated_at: 0,
            remote: None,
            is_repo: true,
            in_the_cloud: false,
        };
        assert_eq!(p.label(), "My API");
        p.remote = Some("acme/trek-api".into());
        assert_eq!(p.label(), "My API  ·  acme/trek-api");
        p.name = "trek-api".into();
        assert_eq!(p.label(), "acme/trek-api", "not the same name twice");
    }

    /// The archived list is what the user archived, newest first: not what an import set aside,
    /// nor a sub-agent or a side chat.
    #[test]
    fn the_archived_list_holds_what_the_user_archived_and_nothing_else() {
        let s = Store::in_memory().unwrap();
        let make = |title: &str, at: Option<i64>, f: fn(&mut Thread)| {
            let mut t = s
                .create_thread(None, AgentId::Codex, None, Effort::High, HandHolding::Auto)
                .unwrap();
            t.title = title.into();
            t.archived_at = at;
            f(&mut t);
            s.save_thread(&t).unwrap();
        };
        make("kept", None, |_| {});
        make("old", Some(10), |_| {});
        make("new", Some(20), |_| {});
        make("hidden by an import", Some(30), |t| {
            t.import_hidden = Some("temp-dir".into())
        });
        make("a sub-agent", Some(40), |t| t.parent_id = Some("p".into()));
        make("a side chat", Some(50), |t| t.side_of = Some("p".into()));
        let titles: Vec<String> = s
            .archived_threads(10)
            .unwrap()
            .into_iter()
            .map(|t| t.title)
            .collect();
        assert_eq!(titles, ["new", "old"]);
        assert_eq!(s.archived_threads(1).unwrap().len(), 1);
    }

    /// A thread keeps its account, and a removed account's threads go back to the normal login
    /// with nothing left to resume: their sessions went with its folder.
    #[test]
    fn a_thread_keeps_its_account_until_the_account_goes() {
        let s = Store::in_memory().unwrap();
        let mut t = s
            .create_thread(None, AgentId::Codex, None, Effort::High, HandHolding::Auto)
            .unwrap();
        assert_eq!(t.account, None);
        t.account = Some("work".into());
        t.native_id = Some("session".into());
        s.save_thread(&t).unwrap();
        let mut other = s
            .create_thread(None, AgentId::Codex, None, Effort::High, HandHolding::Auto)
            .unwrap();
        other.account = Some("home".into());
        other.native_id = Some("other".into());
        s.save_thread(&other).unwrap();
        let read = |id: &str| {
            s.threads()
                .unwrap()
                .into_iter()
                .find(|t| t.id == id)
                .unwrap()
        };
        assert_eq!(read(&t.id).account.as_deref(), Some("work"));
        s.forget_account("work").unwrap();
        let gone = read(&t.id);
        assert_eq!((gone.account, gone.native_id), (None, None));
        let kept = read(&other.id);
        assert_eq!(kept.account.as_deref(), Some("home"));
        assert_eq!(kept.native_id.as_deref(), Some("other"));
    }

    #[test]
    fn a_boards_request_is_listed_only_while_it_waits_for_an_answer() {
        let (s, now) = (Store::in_memory().unwrap(), now_ms());
        let mut t = thread();
        t.for_board = true;
        s.save_thread(&t).unwrap();
        let mut t = s.thread(&t.id).unwrap().unwrap();
        assert!(t.for_board, "it's kept");
        for state in [RunState::Idle, RunState::Working, RunState::Failed] {
            t.run_state = state;
            assert_eq!((t.section(now), t.needs_you()), (None, false));
        }
        assert!(t.own_section(now).is_some(), "a search finds it");
        t.run_state = RunState::NeedsYou;
        assert_eq!(t.section(now), Some(Section::Inbox));
        assert!(t.needs_you());
    }

    #[test]
    fn sections_follow_inbox_rules() {
        let now = now_ms();
        let mut t = thread();
        assert_eq!(t.section(now), Some(Section::Inbox));
        t.run_state = RunState::Working;
        assert_eq!(t.section(now), Some(Section::Working));
        t.run_state = RunState::Idle;
        t.settled_at = Some(now);
        assert_eq!(t.section(now), Some(Section::Settled));
        t.snoozed_until = Some(now + 60_000);
        assert_eq!(t.section(now), Some(Section::Snoozed));
        // Snoozed threads raise their hand.
        t.run_state = RunState::NeedsYou;
        assert_eq!(t.section(now), Some(Section::Inbox));
        t.pinned_at = Some(now);
        assert_eq!(t.section(now), Some(Section::Pinned));
    }

    #[test]
    fn reports_wait_for_their_parent_until_heard() {
        use crate::orchestrate::{Outcome, Report};
        let s = Store::in_memory().unwrap();
        let parent = s
            .create_thread(
                None,
                AgentId::ClaudeCode,
                None,
                Effort::High,
                HandHolding::Auto,
            )
            .unwrap();
        let mut kid = s
            .create_thread(None, AgentId::Codex, None, Effort::High, HandHolding::Auto)
            .unwrap();
        kid.parent_id = Some(parent.id.clone());
        s.save_thread(&kid).unwrap();
        s.await_report(&parent.id, &kid.id).unwrap();
        s.await_report(&parent.id, &kid.id).unwrap();
        assert_eq!(
            s.held_reports().unwrap(),
            [(parent.id.clone(), kid.id.clone(), None)],
            "at work: nothing to say yet"
        );
        let report = Report {
            id: kid.id.clone(),
            title: "Review".into(),
            model: "Sol".into(),
            outcome: Outcome::Done("Looks fine.".into()),
            thread: None,
        };
        s.hold_report(&parent.id, &report).unwrap();
        assert_eq!(
            s.held_reports().unwrap(),
            [(parent.id.clone(), kid.id.clone(), Some(report.clone()))]
        );
        s.drop_report(&parent.id, &kid.id).unwrap();
        assert!(s.held_reports().unwrap().is_empty());
        // Deleting the parent takes what waits for it.
        s.hold_report(
            &parent.id,
            &Report {
                outcome: Outcome::Failed("boom".into()),
                ..report
            },
        )
        .unwrap();
        s.delete_thread(&parent.id).unwrap();
        assert!(s.held_reports().unwrap().is_empty());
    }

    #[test]
    fn sub_agents_stay_out_of_the_sidebar_and_go_with_their_parent() {
        let s = Store::in_memory().unwrap();
        let parent = s
            .create_thread(
                None,
                AgentId::ClaudeCode,
                None,
                Effort::High,
                HandHolding::Auto,
            )
            .unwrap();
        let mut child = s
            .create_thread(
                None,
                AgentId::Codex,
                Some("gpt-5.6-sol".into()),
                Effort::High,
                HandHolding::Supervised,
            )
            .unwrap();
        child.parent_id = Some(parent.id.clone());
        s.save_thread(&child).unwrap();
        let mut grandchild = s
            .create_thread(
                None,
                AgentId::Codex,
                None,
                Effort::Low,
                HandHolding::Supervised,
            )
            .unwrap();
        grandchild.parent_id = Some(child.id.clone());
        s.save_thread(&grandchild).unwrap();
        let other = s
            .create_thread(None, AgentId::Codex, None, Effort::Low, HandHolding::Auto)
            .unwrap();
        for t in [&child, &grandchild] {
            s.append_items(
                &t.id,
                [(
                    "x-".to_string() + &t.id,
                    &Item::Assistant {
                        text: "found it".into(),
                    },
                )]
                .iter()
                .map(|(i, it)| (i.as_str(), *it)),
            )
            .unwrap();
        }

        let back = s.thread(&child.id).unwrap().unwrap();
        assert_eq!(back.parent_id.as_deref(), Some(parent.id.as_str()), "kept");
        assert_eq!(s.sub_agents(&parent.id).unwrap(), [back.clone()]);
        assert!(s.sub_agents(&other.id).unwrap().is_empty());
        let now = now_ms();
        assert_eq!(back.section(now), None, "not in the sidebar");
        assert_eq!(
            back.own_section(now),
            Some(Section::Inbox),
            "a search can still list it"
        );

        s.delete_thread(&parent.id).unwrap();
        for t in [&parent, &child, &grandchild] {
            assert!(s.thread(&t.id).unwrap().is_none());
            assert!(s.items(&t.id).unwrap().is_empty());
        }
        assert!(
            s.thread(&other.id).unwrap().is_some(),
            "only the family goes"
        );

        // A sub-agent saved after its parent was deleted is dropped at launch. One whose parent
        // only can't be found stays.
        let mut stray = s
            .create_thread(None, AgentId::Codex, None, Effort::Low, HandHolding::Auto)
            .unwrap();
        stray.parent_id = Some(parent.id.clone());
        s.save_thread(&stray).unwrap();
        let mut lost = s
            .create_thread(None, AgentId::Codex, None, Effort::Low, HandHolding::Auto)
            .unwrap();
        lost.parent_id = Some("nowhere".into());
        s.save_thread(&lost).unwrap();
        let dropped: Vec<String> = s
            .drop_orphan_side_chats()
            .unwrap()
            .into_iter()
            .map(|(t, _)| t.id)
            .collect();
        assert_eq!(dropped, [stray.id]);
        assert!(s.thread(&lost.id).unwrap().is_some());
    }

    #[test]
    fn dropping_an_orphan_returns_its_descendants_checkpoints_too() {
        let s = Store::in_memory().unwrap();
        let mut side = s
            .create_thread(None, AgentId::Codex, None, Effort::Low, HandHolding::Auto)
            .unwrap();
        side.side_of = Some("draft".into());
        s.save_thread(&side).unwrap();
        let mut sub = s
            .create_thread(None, AgentId::Codex, None, Effort::Low, HandHolding::Auto)
            .unwrap();
        sub.parent_id = Some(side.id.clone());
        s.save_thread(&sub).unwrap();
        let mut subsub = s
            .create_thread(None, AgentId::Codex, None, Effort::Low, HandHolding::Auto)
            .unwrap();
        subsub.parent_id = Some(sub.id.clone());
        s.save_thread(&subsub).unwrap();
        let other = s
            .create_thread(None, AgentId::Codex, None, Effort::Low, HandHolding::Auto)
            .unwrap();
        for t in [&sub, &subsub, &other] {
            let mut tr = Transcript::default();
            tr.push(Item::User {
                text: "go".into(),
                images: vec![],
                at: None,
                resume: None,
                aside: false,
            });
            s.save_transcript(&t.id, &mut tr).unwrap();
            s.add_checkpoint(&t.id, &tr.ids()[0], Path::new("/tmp/repo"), "abc")
                .unwrap();
        }
        let gone = s.drop_orphan_side_chats().unwrap();
        let mut got: Vec<(String, usize)> =
            gone.iter().map(|(t, c)| (t.id.clone(), c.len())).collect();
        got.sort();
        let mut want = vec![
            (side.id.clone(), 0),
            (sub.id.clone(), 1),
            (subsub.id.clone(), 1),
        ];
        want.sort();
        assert_eq!(
            got, want,
            "every thread that went comes back with its checkpoints"
        );
        for t in [&side, &sub, &subsub] {
            assert!(s.thread(&t.id).unwrap().is_none());
        }
        assert!(s.thread(&other.id).unwrap().is_some());
        assert_eq!(s.checkpoints(&other.id).unwrap().len(), 1);
    }

    /// Closed, a store and its clones let go of the file (so it can be deleted, on Windows too)
    /// and go on working in memory.
    #[test]
    fn basecamps_first_read_of_everything_leaves_no_pages_in_memory() {
        let dir = crate::import::Scratch::new();
        let s = Store::open(&dir.0.join("trek.sqlite")).unwrap();
        // Every page through the cache, as past the part of a large store that's mapped.
        let unmapped = |c: &Connection| c.execute_batch("PRAGMA mmap_size = 0;");
        s.with(unmapped).and_then(|()| s.reading(unmapped)).unwrap();
        let t = s
            .create_thread(
                None,
                AgentId::ClaudeCode,
                None,
                Effort::High,
                HandHolding::Auto,
            )
            .unwrap();
        let rows = (0..2_000).map(|n| Item::Notice {
            text: format!("{n} {}", "word ".repeat(400)).into(),
        });
        let mut rows = crate::transcript::Transcript::unsaved(rows.collect());
        s.save_transcript(&t.id, &mut rows).unwrap();
        s.shrink_memory();
        let least = s.cached_bytes();
        assert_eq!(s.items(&t.id).unwrap().len(), 2_000);
        assert!(s.cached_bytes() > least + 1_000_000, "reading fills it");
        let cache = crate::basecamp::Cache::default();
        cache.with(&s, |_| ()).unwrap();
        assert!(s.cached_bytes() < least + 200_000, "{}", s.cached_bytes());
    }

    #[test]
    fn a_closed_store_lets_go_of_its_file_for_every_clone() {
        let dir = std::env::temp_dir().join(format!("trek-close-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("trek.sqlite");
        let s = Store::open(&path).unwrap();
        let clone = s.clone();
        s.ensure_project(Path::new("/tmp/before")).unwrap();
        s.close().unwrap();
        std::fs::remove_dir_all(&dir).expect("nothing holds the file");
        assert!(
            clone.projects().unwrap().is_empty(),
            "an empty database now"
        );
        clone.ensure_project(Path::new("/tmp/after")).unwrap();
        assert_eq!(s.projects().unwrap().len(), 1, "the clones share it");
        assert!(!dir.exists(), "and none of it went back to the folder");
    }

    #[test]
    fn threads_an_agent_started_keep_their_lineage_and_stay_in_the_sidebar() {
        let dir = std::env::temp_dir().join(format!("trek-lineage-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("trek.sqlite");
        {
            // A database from before lineage, with a thread in it.
            let c = Connection::open(&path).unwrap();
            c.execute_batch(SCHEMA).unwrap();
            c.execute(
                "INSERT INTO threads (id, title, agent, effort, hand_holding, source, created_at, updated_at, last_seen_at) VALUES ('old', 'Old', 'claude-code', 'high', 'auto', 'trek', 1, 1, 1)",
                [],
            )
            .unwrap();
        }
        let s = Store::open(&path).unwrap();
        let old = s.thread("old").unwrap().unwrap();
        assert_eq!(
            (old.started_by.as_deref(), old.continued_from.as_deref()),
            (None, None),
            "older threads have no lineage"
        );
        let mut started = s
            .create_thread(None, AgentId::Codex, None, Effort::High, HandHolding::Auto)
            .unwrap();
        started.started_by = Some("old".into());
        s.save_thread(&started).unwrap();
        let mut next = s
            .create_thread(None, AgentId::Codex, None, Effort::High, HandHolding::Auto)
            .unwrap();
        next.started_by = Some("old".into());
        next.continued_from = Some(started.id.clone());
        next.notify_starter = true;
        s.save_thread(&next).unwrap();
        // The rows standing for the links are transcript items like any other.
        let row = crate::lineage::row(
            crate::lineage::Link::ContinuedFrom,
            &started.id,
            "Fix the cache",
        );
        s.append_items(&next.id, [("r", &row)]).unwrap();
        drop(s);
        let s = Store::open(&path).unwrap();
        let back = s.thread(&next.id).unwrap().unwrap();
        assert_eq!(
            (
                back.started_by.as_deref(),
                back.continued_from.as_deref(),
                back.notify_starter
            ),
            (Some("old"), Some(started.id.as_str()), true)
        );
        assert!(
            !s.thread("old").unwrap().unwrap().notify_starter,
            "older threads tell nobody"
        );
        assert_eq!(s.items(&next.id).unwrap(), [row]);
        assert_eq!(
            back.section(now_ms()),
            Some(Section::Inbox),
            "in the sidebar, unlike a sub-agent"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn thread_round_trips_through_sqlite() {
        let s = Store::in_memory().unwrap();
        let t = s
            .create_thread(
                None,
                AgentId::Codex,
                Some("gpt-6-astra".into()),
                Effort::Max,
                HandHolding::FullAccess,
            )
            .unwrap();
        let back = s.thread(&t.id).unwrap().unwrap();
        assert_eq!(back, t);
        let hi = Item::User {
            text: "hi".into(),
            images: vec![],
            at: None,
            resume: None,
            aside: false,
        };
        let hello = Item::Assistant {
            text: "hello".into(),
        };
        s.append_items(&t.id, [("a", &hi), ("b", &hello)]).unwrap();
        assert_eq!(s.items(&t.id).unwrap(), vec![hi, hello]);
    }

    fn said(t: &str) -> Item {
        Item::Assistant { text: t.into() }
    }

    fn texts(s: &Store, thread: &str) -> Vec<String> {
        s.items(thread)
            .unwrap()
            .into_iter()
            .map(|i| {
                if let Item::Assistant { text } = i {
                    text
                } else {
                    String::new()
                }
            })
            .collect()
    }

    #[test]
    fn items_append_update_delete_and_truncate_by_id() {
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
        let other = s
            .create_thread(
                None,
                AgentId::ClaudeCode,
                None,
                Effort::High,
                HandHolding::Auto,
            )
            .unwrap();
        s.append_items(&t.id, [("1", &said("one")), ("2", &said("two"))])
            .unwrap();
        s.append_items(&other.id, [("x", &said("elsewhere"))])
            .unwrap();
        s.append_items(&t.id, [("3", &said("three")), ("4", &said("four"))])
            .unwrap();
        assert_eq!(texts(&s, &t.id), ["one", "two", "three", "four"]);

        assert!(s.update_item("2", &said("TWO")).unwrap());
        assert!(!s.update_item("missing", &said("?")).unwrap());
        assert_eq!(s.delete_items(&["3".into(), "missing".into()]).unwrap(), 1);
        assert_eq!(texts(&s, &t.id), ["one", "TWO", "four"]);
        let ids: Vec<String> = s
            .items_with_ids(&t.id)
            .unwrap()
            .into_iter()
            .map(|(id, _)| id)
            .collect();
        assert_eq!(ids, ["1", "2", "4"]);

        // Appending after a delete continues the order.
        s.append_items(&t.id, [("5", &said("five"))]).unwrap();
        // The end of one, in order, and no other thread's.
        let last = |n| s.last_items(&t.id, n).unwrap();
        assert_eq!(last(2), [said("four"), said("five")]);
        assert_eq!(last(9), s.items(&t.id).unwrap());
        assert_eq!(s.truncate_after(&t.id, "2").unwrap(), 2);
        assert_eq!(texts(&s, &t.id), ["one", "TWO"]);
        assert!(s.truncate_after(&t.id, "x").is_err());
        assert_eq!(s.truncate_items(&t.id, 1).unwrap(), 1);
        assert_eq!(s.truncate_items(&t.id, 5).unwrap(), 0);
        assert_eq!(texts(&s, &t.id), ["one"]);
        assert_eq!(texts(&s, &other.id), ["elsewhere"]);
        assert_eq!(s.clear_items(&t.id).unwrap(), 1);
        assert!(s.items(&t.id).unwrap().is_empty());
    }

    #[test]
    fn saving_a_transcript_writes_only_what_changed() {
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
        let mut tr = Transcript::default();
        tr.push(Item::User {
            text: "go".into(),
            images: vec![],
            at: Some(1),
            resume: None,
            aside: false,
        });
        tr.push(Item::Reasoning {
            text: String::new(),
        });
        let answer = tr.push(said("work"));
        s.save_transcript(&t.id, &mut tr).unwrap();
        assert!(!tr.is_dirty());
        let created: Vec<i64> = s
            .with(|c| {
                c.prepare("SELECT created_at FROM items ORDER BY seq")?
                    .query_map([], |r| r.get(0))?
                    .collect()
            })
            .unwrap();

        // Mid-turn: the streaming answer grows, a tool starts; the empty thought goes at turn end.
        if let Some(Item::Assistant { text }) = tr.get_mut(answer) {
            text.push_str("ing on it");
        }
        tr.push(Item::Tool {
            id: "t1".into(),
            title: "Ran command".into(),
            detail: "ls".into(),
            output: String::new(),
            status: ToolStatus::Running,
        });
        tr.retain(|i| !matches!(i, Item::Reasoning { text } if text.is_empty()));
        if let Some(Item::Tool { status, .. }) =
            tr.rfind_mut(|i| matches!(i, Item::Tool { id, .. } if id == "t1"))
        {
            *status = ToolStatus::Done;
        }
        let c = tr.changes();
        assert_eq!(
            (c.removed.len(), c.changed.len(), c.appended.len()),
            (1, 1, 1)
        );
        s.save_transcript(&t.id, &mut tr).unwrap();

        let back = s.items_with_ids(&t.id).unwrap();
        assert_eq!(
            back.iter().map(|(id, _)| id.clone()).collect::<Vec<_>>(),
            tr.ids()
        );
        assert_eq!(
            back.into_iter().map(|(_, i)| i).collect::<Vec<_>>(),
            tr.to_vec()
        );
        // Rows that were there keep their created_at.
        let first: i64 = s
            .with(|c| {
                c.query_row(
                    "SELECT created_at FROM items WHERE id = ?1",
                    [&tr.ids()[0]],
                    |r| r.get(0),
                )
            })
            .unwrap();
        assert_eq!(first, created[0]);
        // Saving with nothing changed writes nothing.
        let writes = |s: &Store| s.with(|c| Ok(c.total_changes())).unwrap();
        let before = writes(&s);
        s.save_transcript(&t.id, &mut tr).unwrap();
        assert_eq!(writes(&s), before);
    }

    #[test]
    fn old_transcripts_get_stable_ids_on_open() {
        let dir = std::env::temp_dir().join(format!("trek-migrate-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("trek.sqlite");
        {
            // The schema before stable ids: rows keyed by (thread, seq), rewritten on every save.
            let c = Connection::open(&path).unwrap();
            c.execute_batch(
                "CREATE TABLE items (thread_id TEXT NOT NULL, seq INTEGER NOT NULL, data TEXT NOT NULL, created_at INTEGER NOT NULL, PRIMARY KEY (thread_id, seq));",
            )
            .unwrap();
            for (thread, seq, text) in [
                ("a", 1, "a-second"),
                ("a", 0, "a-first"),
                ("b", 0, "b-only"),
            ] {
                let data = serde_json::to_string(&said(text)).unwrap();
                c.execute(
                    "INSERT INTO items VALUES (?1, ?2, ?3, ?4)",
                    params![thread, seq, data, 42 + seq],
                )
                .unwrap();
            }
        }
        let s = Store::open(&path).unwrap();
        assert_eq!(texts(&s, "a"), ["a-first", "a-second"]);
        assert_eq!(texts(&s, "b"), ["b-only"]);
        let rows = s.items_with_ids("a").unwrap();
        assert!(rows.iter().all(|(id, _)| uuid::Uuid::parse_str(id).is_ok()));
        assert_ne!(rows[0].0, rows[1].0);
        let created: Vec<i64> = s
            .with(|c| {
                c.prepare("SELECT created_at FROM items WHERE thread_id = 'a' ORDER BY seq")?
                    .query_map([], |r| r.get(0))?
                    .collect()
            })
            .unwrap();
        assert_eq!(created, [42, 43]);
        // Ids survive reopening, and old rows become searchable once backfilled.
        drop(s);
        let s = Store::open(&path).unwrap();
        assert_eq!(s.items_with_ids("a").unwrap(), rows);
        while s.backfill_search(100).unwrap() {}
        let t = s
            .create_thread(
                None,
                AgentId::ClaudeCode,
                None,
                Effort::High,
                HandHolding::Auto,
            )
            .unwrap();
        s.with(|c| {
            c.execute(
                "UPDATE items SET thread_id = ?1 WHERE thread_id = 'a'",
                [&t.id],
            )
        })
        .unwrap();
        assert_eq!(s.search("second", 5).unwrap()[0].position, Some(1));
        drop(s);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn ids_without_a_default_get_one_and_keep_their_rows() {
        let dir = std::env::temp_dir().join(format!("trek-migrate-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("trek.sqlite");
        let (thread, rows) = {
            let s = Store::open(&path).unwrap();
            let t = s
                .create_thread(
                    None,
                    AgentId::ClaudeCode,
                    None,
                    Effort::High,
                    HandHolding::Auto,
                )
                .unwrap();
            let mut tr = Transcript::default();
            tr.push(Item::User {
                text: "harbour lights".into(),
                images: vec![],
                at: None,
                resume: None,
                aside: false,
            });
            tr.push(said("the harbour is dark"));
            s.save_transcript(&t.id, &mut tr).unwrap();
            // Put the table back the way the first build with ids made it: no default for `id`.
            s.with(|c| {
                c.execute_batch(
                    "PRAGMA writable_schema = ON;
                     UPDATE sqlite_master SET sql = 'CREATE TABLE items (pk INTEGER PRIMARY KEY, id TEXT NOT NULL UNIQUE, thread_id TEXT NOT NULL, seq INTEGER NOT NULL, data TEXT NOT NULL, created_at INTEGER NOT NULL, UNIQUE (thread_id, seq))' WHERE type = 'table' AND name = 'items';
                     PRAGMA writable_schema = OFF;",
                )
            })
            .unwrap();
            let pks: Vec<(i64, String)> = s
                .with(|c| {
                    c.prepare("SELECT pk, id FROM items ORDER BY seq")?
                        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
                        .collect()
                })
                .unwrap();
            (t.id, pks)
        };
        {
            let c = Connection::open(&path).unwrap();
            let insert = c.execute(
                "INSERT INTO items (thread_id, seq, data, created_at) VALUES ('x', 0, '{}', 1)",
                [],
            );
            assert!(insert.is_err(), "the reconstructed table has no default");
        }
        let s = Store::open(&path).unwrap();
        let pks: Vec<(i64, String)> = s
            .with(|c| {
                c.prepare("SELECT pk, id FROM items ORDER BY seq")?
                    .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
                    .collect()
            })
            .unwrap();
        assert_eq!(pks, rows);
        // The index is set up again (triggers included) and refilled in the background.
        while s.backfill_search(100).unwrap() {}
        assert_eq!(
            s.search("harbour", 5).unwrap()[0].item_id.as_deref(),
            Some(rows[0].1.as_str())
        );
        let data = serde_json::to_string(&said("lighthouse keeper")).unwrap();
        s.with(|c| {
            c.execute(
                "INSERT INTO items (thread_id, seq, data, created_at) VALUES (?1, 2, ?2, 1)",
                params![thread, data],
            )
        })
        .unwrap();
        assert_eq!(s.search("lighthouse", 5).unwrap()[0].position, Some(2));
        drop(s);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn checkpoints_resume_points_and_retired_sessions_are_kept() {
        let s = Store::in_memory().unwrap();
        let mut t = s
            .create_thread(
                None,
                AgentId::ClaudeCode,
                None,
                Effort::High,
                HandHolding::Auto,
            )
            .unwrap();
        t.native_id = Some("s2".into());
        t.native_at = Some("m9".into());
        t.reopen = Some(crate::rewind::Reopen::Native {
            session: "s1".into(),
            at: Some("m3".into()),
            fork: true,
        });
        s.save_thread(&t).unwrap();
        assert_eq!(s.thread(&t.id).unwrap().unwrap(), t);

        // A message's resume point is stored with it.
        let sent = Item::User {
            text: "go".into(),
            images: vec![],
            at: Some(1),
            resume: Some(ResumePoint {
                session: "s2".into(),
                after: Some("m9".into()),
            }),
            aside: false,
        };
        s.append_items(&t.id, [("u1", &sent)]).unwrap();
        assert_eq!(s.items(&t.id).unwrap(), [sent]);

        let repo = Path::new("/tmp/repo");
        s.add_checkpoint(&t.id, "u1", repo, "aaa").unwrap();
        s.add_checkpoint(&t.id, "u2", repo, "bbb").unwrap();
        assert_eq!(
            s.checkpoint(&t.id, "u2").unwrap().map(|c| (c.repo, c.sha)),
            Some((repo.to_path_buf(), "bbb".to_string()))
        );
        assert_eq!(
            s.checkpoints(&t.id)
                .unwrap()
                .iter()
                .map(|c| c.item_id.as_str())
                .collect::<Vec<_>>(),
            ["u1", "u2"]
        );
        assert_eq!(
            s.delete_checkpoints(&t.id, &["u1".into(), "nope".into()])
                .unwrap(),
            1
        );
        assert!(s.checkpoint(&t.id, "u1").unwrap().is_none());

        // Sessions a thread moved on from count as Trek's, so imports leave them out.
        s.retire_session("s1", &t.id).unwrap();
        assert_eq!(
            s.trek_native_ids().unwrap(),
            HashSet::from(["s1".to_string(), "s2".to_string()])
        );
        s.delete_thread(&t.id).unwrap();
        assert!(s.checkpoints(&t.id).unwrap().is_empty());
    }

    #[test]
    fn a_session_an_imported_thread_went_on_with_in_another_agent_is_trek_s() {
        let s = Store::in_memory().unwrap();
        let thread = |source: ThreadSource, agent: AgentId, native: &str| {
            let mut t = s
                .create_thread(None, agent, None, Effort::High, HandHolding::Auto)
                .unwrap();
            t.source = source;
            t.native_id = Some(native.into());
            s.save_thread(&t).unwrap();
        };
        // Imported from Codex, continued here in Claude Code: its session is a Claude one, which
        // Claude Code's history lists too. Imported and still on its own agent: not Trek's.
        thread(ThreadSource::Codex, AgentId::ClaudeCode, "claude-session");
        thread(ThreadSource::ClaudeCode, AgentId::ClaudeCode, "own-session");
        thread(ThreadSource::Codex, AgentId::Codex, "codex-session");
        assert_eq!(
            s.trek_native_ids().unwrap(),
            HashSet::from(["claude-session".to_string()])
        );
    }

    #[test]
    fn tool_line_counts_are_kept_per_thread() {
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
        let other = s
            .create_thread(None, AgentId::Codex, None, Effort::High, HandHolding::Auto)
            .unwrap();
        s.set_tool_lines(&t.id, "e1", Some((12, 3))).unwrap();
        s.set_tool_lines(&t.id, "e2", Some((4, 0))).unwrap();
        s.set_tool_lines(&other.id, "e1", Some((1, 1))).unwrap();
        // The result's patch replaces the estimate; a denied edit drops it.
        s.set_tool_lines(&t.id, "e1", Some((10, 3))).unwrap();
        s.set_tool_lines(&t.id, "e2", None).unwrap();
        assert_eq!(
            s.tool_lines(&t.id).unwrap(),
            HashMap::from([("e1".to_string(), (10, 3))])
        );
        s.delete_thread(&t.id).unwrap();
        assert!(s.tool_lines(&t.id).unwrap().is_empty());
        assert_eq!(s.tool_lines(&other.id).unwrap().len(), 1);
    }

    #[test]
    fn saving_a_thread_keeps_its_row() {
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
        let rowid = |s: &Store| -> i64 {
            s.with(|c| {
                c.query_row("SELECT rowid FROM threads WHERE id = ?1", [&t.id], |r| {
                    r.get(0)
                })
            })
            .unwrap()
        };
        let before = rowid(&s);
        s.update_thread(&t.id, |t| t.title = "Renamed".into())
            .unwrap();
        assert_eq!(rowid(&s), before);
        // Another thread claiming the same agent session replaces it, as INSERT OR REPLACE did.
        s.update_thread(&t.id, |t| t.native_id = Some("sess".into()))
            .unwrap();
        let mut b = s
            .create_thread(
                None,
                AgentId::ClaudeCode,
                None,
                Effort::High,
                HandHolding::Auto,
            )
            .unwrap();
        b.native_id = Some("sess".into());
        s.save_thread(&b).unwrap();
        assert!(s.thread(&t.id).unwrap().is_none());
        assert_eq!(s.threads().unwrap().len(), 1);
    }

    #[test]
    fn a_panic_holding_the_lock_leaves_the_store_usable() {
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
        let held = s.clone();
        let id = t.id.clone();
        let _ = std::thread::spawn(move || {
            let mut conn = lock(&held.conn);
            let tx = conn.transaction().unwrap();
            tx.execute(
                "UPDATE threads SET title = 'half done' WHERE id = ?1",
                [&id],
            )
            .unwrap();
            panic!("mid-write");
        })
        .join();
        assert!(s.conn.is_poisoned());
        // The cut-short write rolled back, and later calls go on.
        assert_eq!(s.thread(&t.id).unwrap().unwrap().title, t.title);
        s.update_thread(&t.id, |t| t.title = "Still here".into())
            .unwrap();
        assert_eq!(s.thread(&t.id).unwrap().unwrap().title, "Still here");
    }

    /// Both copies of a thread had written to another, or been written to by it: what either waited
    /// for, and the news neither has heard, is the one thread's.
    #[test]
    fn two_copies_of_a_thread_wait_for_what_either_did() {
        for (waits_in_gone, side) in [(true, 0), (true, 1), (false, 0), (false, 1)] {
            let s = Store::in_memory().unwrap();
            let new = || {
                let (agent, level) = (AgentId::ClaudeCode, HandHolding::Auto);
                s.create_thread(None, agent, None, Effort::High, level)
                    .unwrap()
            };
            let (mut gone, mut kept, peer) = (new(), new(), new());
            gone.native_id = Some("sess".into());
            s.save_thread(&gone).unwrap();
            let report = |id: &str| crate::orchestrate::Report {
                id: id.into(),
                title: "Plan".into(),
                model: "Sol".into(),
                outcome: crate::orchestrate::Outcome::Done("Yes".into()),
                thread: Some("finished".into()),
            };
            let (waits, heard) = match waits_in_gone {
                true => (&gone.id, &kept.id),
                false => (&kept.id, &gone.id),
            };
            // `side`: whether the copies were written to, or wrote.
            let (told, by) = match side {
                0 => {
                    s.await_reply(waits, &peer.id).unwrap();
                    s.hold_reply(&peer.id, &report(heard)).unwrap();
                    (kept.id.clone(), peer.id.clone())
                }
                _ => {
                    s.await_reply(&peer.id, waits).unwrap();
                    s.hold_reply(heard, &report(&peer.id)).unwrap();
                    (peer.id.clone(), kept.id.clone())
                }
            };
            kept.native_id = Some("sess".into());
            s.save_thread(&kept).unwrap();
            assert!(s.thread(&gone.id).unwrap().is_none());
            let case = format!("{waits_in_gone} {side}");
            assert_eq!(
                s.awaited_replies().unwrap(),
                [(told.clone(), by.clone())],
                "{case}"
            );
            let held = s.held_reports().unwrap();
            assert_eq!(held, [(by, told.clone(), Some(report(&told)))], "{case}");
        }
    }

    /// The news kept is the latest, by when it came itself: not by when older news, heard since,
    /// did.
    #[test]
    fn the_news_kept_of_two_copies_keeps_its_own_time() {
        // Each copy's row: its news, and when that (or what it had before) came.
        for (gone_has, kept_has, want) in [
            ((Some("old"), 10), (None, 30), ("old", 10)),
            ((None, 30), (Some("old"), 10), ("old", 10)),
            ((Some("old"), 10), (Some("new"), 20), ("new", 20)),
            ((Some("new"), 20), (Some("old"), 10), ("new", 20)),
        ] {
            let s = Store::in_memory().unwrap();
            let new = || {
                let (agent, level) = (AgentId::ClaudeCode, HandHolding::Auto);
                s.create_thread(None, agent, None, Effort::High, level)
                    .unwrap()
            };
            let (mut gone, mut kept, peer) = (new(), new(), new());
            gone.native_id = Some("sess".into());
            s.save_thread(&gone).unwrap();
            for (id, (report, at)) in [(&gone.id, gone_has), (&kept.id, kept_has)] {
                s.with(|c| {
                    c.execute(
                        "INSERT INTO awaited_replies (thread_id, by_thread, awaited, report, at) VALUES (?1, ?2, 1, ?3, ?4)",
                        params![id, peer.id, report, at],
                    )?;
                    Ok(())
                })
                .unwrap();
            }
            kept.native_id = Some("sess".into());
            s.save_thread(&kept).unwrap();
            let row: (String, i64) = s
                .with(|c| {
                    Ok(
                        c.query_row("SELECT report, at FROM awaited_replies", [], |r| {
                            Ok((r.get(0)?, r.get(1)?))
                        })?,
                    )
                })
                .unwrap();
            assert_eq!((row.0.as_str(), row.1), want);
        }
    }

    #[test]
    fn a_thread_taking_over_a_session_absorbs_the_other_leaving_no_orphans() {
        let s = Store::in_memory().unwrap();
        let new = || {
            s.create_thread(
                None,
                AgentId::ClaudeCode,
                None,
                Effort::High,
                HandHolding::Auto,
            )
            .unwrap()
        };
        let (mut a, boss) = (new(), new());
        a.native_id = Some("sess".into());
        s.save_thread(&a).unwrap();
        s.append_items(&a.id, [("i1", &said("hi"))]).unwrap();
        s.add_checkpoint(&a.id, "i1", Path::new("/repo"), "abc")
            .unwrap();
        s.set_review(&a.id, Some("{}")).unwrap();
        s.set_review_notes(&a.id, Some("{}")).unwrap();
        s.set_told_notes(&a.id, "notes").unwrap();
        s.set_context(&a.id, 1, 2).unwrap();
        s.set_steps(&a.id, &Default::default()).unwrap();
        s.set_tool_lines(&a.id, "e1", Some((1, 1))).unwrap();
        s.record_usage(
            &a.id,
            1,
            &AgentId::ClaudeCode,
            None,
            &crate::types::TokenUsage {
                input: 5,
                ..Default::default()
            },
            None,
        )
        .unwrap();
        s.record_stop(&a.id, 1, 2, true).unwrap();
        s.retire_session("older", &a.id).unwrap();
        s.await_report(&boss.id, &a.id).unwrap();
        let mut side = new();
        side.side_of = Some(a.id.clone());
        s.save_thread(&side).unwrap();
        let mut child = new();
        child.parent_id = Some(a.id.clone());
        s.save_thread(&child).unwrap();
        s.await_report(&a.id, &child.id).unwrap();
        s.await_reply(&a.id, &boss.id).unwrap();
        s.await_reply(&boss.id, &a.id).unwrap();
        let (peer, reply) = (
            new(),
            crate::orchestrate::Report {
                id: a.id.clone(),
                title: "Plan".into(),
                model: "Sol".into(),
                outcome: crate::orchestrate::Outcome::Done("Yes".into()),
                thread: Some("finished".into()),
            },
        );
        s.hold_reply(&peer.id, &reply).unwrap();

        let mut b = new();
        b.native_id = Some("sess".into());
        s.save_thread(&b).unwrap();
        assert!(s.thread(&a.id).unwrap().is_none());
        // Its side chats, sub-agents and awaited reports are b's now; its retired session stays retired.
        assert_eq!(
            s.thread(&side.id).unwrap().unwrap().side_of.as_deref(),
            Some(b.id.as_str())
        );
        assert_eq!(
            s.thread(&child.id).unwrap().unwrap().parent_id.as_deref(),
            Some(b.id.as_str())
        );
        // An answer of its that wasn't heard yet is told as b's, once.
        let reply = crate::orchestrate::Report {
            id: b.id.clone(),
            ..reply
        };
        assert_eq!(
            s.held_reports().unwrap(),
            vec![
                (b.id.clone(), child.id.clone(), None),
                (peer.id.clone(), b.id.clone(), Some(reply))
            ]
        );
        s.drop_report(&peer.id, &b.id).unwrap();
        assert_eq!(
            s.held_reports().unwrap(),
            vec![(b.id.clone(), child.id.clone(), None)]
        );
        assert_eq!(
            s.awaited_replies().unwrap(),
            [
                (b.id.clone(), boss.id.clone()),
                (boss.id.clone(), b.id.clone())
            ]
        );
        assert!(s.trek_native_ids().unwrap().contains("older"));
        let refs =
            |sql: &str| -> i64 { s.with(|c| c.query_row(sql, [&a.id], |r| r.get(0))).unwrap() };
        for table in [
            "items",
            "tool_lines",
            "told_notes",
            "reviews",
            "review_notes",
            "thread_context",
            "thread_steps",
            "token_usage",
            "turn_stops",
            "retired_sessions",
            "title_docs",
        ] {
            assert_eq!(
                refs(&format!(
                    "SELECT COUNT(*) FROM {table} WHERE thread_id = ?1"
                )),
                0,
                "{table}"
            );
        }
        assert_eq!(
            refs("SELECT COUNT(*) FROM wakes WHERE child_id = ?1 OR parent_id = ?1"),
            0
        );
        // Its checkpoints are left to the sweep, which drops their refs too.
        assert!(
            s.stale_checkpoints(0)
                .unwrap()
                .iter()
                .any(|(t, _)| *t == a.id)
        );
    }

    #[test]
    fn the_schema_version_is_kept_and_a_newer_one_keeps_transcripts_whole() {
        let dir = std::env::temp_dir().join(format!("trek-user-version-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("trek.sqlite");
        let version = |path: &Path| -> u32 {
            Connection::open(path)
                .unwrap()
                .query_row("PRAGMA user_version", [], |r| r.get(0))
                .unwrap()
        };
        let t = {
            let s = Store::open(&path).unwrap();
            assert_eq!(s.newer_schema(), None);
            let t = s
                .create_thread(
                    None,
                    AgentId::ClaudeCode,
                    None,
                    Effort::High,
                    HandHolding::Auto,
                )
                .unwrap();
            s.append_items(&t.id, [("a", &said("a")), ("b", &said("b"))])
                .unwrap();
            t
        };
        assert_eq!(version(&path), SCHEMA_VERSION);
        // A newer build wrote it, with a kind this build can't read.
        let c = Connection::open(&path).unwrap();
        c.pragma_update(None, "user_version", SCHEMA_VERSION + 1)
            .unwrap();
        c.execute(
            "UPDATE items SET data = '{\"kind\":\"future\"}' WHERE id = 'b'",
            [],
        )
        .unwrap();
        drop(c);
        let s = Store::open(&path).unwrap();
        assert_eq!(s.newer_schema(), Some(SCHEMA_VERSION + 1));
        assert_eq!(version(&path), SCHEMA_VERSION + 1);
        assert_eq!(texts(&s, &t.id), ["a"]);
        assert!(s.clear_items(&t.id).is_err());
        assert!(s.truncate_items(&t.id, 0).is_err());
        assert!(s.truncate_after(&t.id, "a").is_err());
        assert!(s.delete_items(&["a".into()]).is_err());
        let mut tr = Transcript::stored(s.items_with_ids(&t.id).unwrap());
        tr.truncate(0);
        assert!(s.save_transcript(&t.id, &mut tr).is_err());
        // Adding to a transcript loses nothing.
        let mut tr = Transcript::stored(s.items_with_ids(&t.id).unwrap());
        tr.push(said("c"));
        s.save_transcript(&t.id, &mut tr).unwrap();
        let rows: i64 = s
            .with(|c| {
                c.query_row(
                    "SELECT COUNT(*) FROM items WHERE thread_id = ?1",
                    [&t.id],
                    |r| r.get(0),
                )
            })
            .unwrap();
        assert_eq!(rows, 3);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn truncating_keeps_rows_it_cant_read() {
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
        s.append_items(
            &t.id,
            [("a", &said("a")), ("b", &said("b")), ("c", &said("c"))],
        )
        .unwrap();
        s.with(|c| {
            c.execute(
                "UPDATE items SET data = '{\"kind\":\"future\"}' WHERE id = 'b'",
                [],
            )
        })
        .unwrap();
        // `items` shows [a, c]: keeping one keeps a, and the row between a and c.
        assert_eq!(s.truncate_items(&t.id, 1).unwrap(), 1);
        let ids: Vec<String> = s
            .with(|c| {
                c.prepare("SELECT id FROM items ORDER BY seq")?
                    .query_map([], |r| r.get(0))?
                    .collect()
            })
            .unwrap();
        assert_eq!(ids, ["a", "b"]);
    }

    #[test]
    fn a_pause_and_its_queued_messages_survive_a_relaunch() {
        use crate::limit::{LimitScope, Pause, Queued};
        let dir = std::env::temp_dir().join(format!("trek-migrate-pause-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("trek.sqlite");
        {
            // A database from before pauses, with a thread in it.
            let c = Connection::open(&path).unwrap();
            c.execute_batch(SCHEMA).unwrap();
            c.execute(
                "INSERT INTO threads (id, title, agent, effort, hand_holding, source, created_at, updated_at, last_seen_at) VALUES ('old', 'Old', 'claude-code', 'high', 'auto', 'trek', 1, 1, 1)",
                [],
            )
            .unwrap();
        }
        let s = Store::open(&path).unwrap();
        assert_eq!(s.thread("old").unwrap().unwrap().paused, None);
        let mut pause = Pause::new(
            "You've hit your session limit · resets 7:40pm".into(),
            Some(1_790_984_400_000),
            LimitScope::Session,
            5,
            true,
        );
        pause.queued = vec![
            Queued::new("then the tests", vec![]),
            Queued::new("and the docs", vec![dir.join("a.png")]),
        ];
        s.update_thread("old", |t| t.paused = Some(pause.clone()))
            .unwrap();
        let limit = Item::Limit {
            text: pause.message.clone(),
            resets_at: pause.resets_at,
            scope: LimitScope::Session,
        };
        let handoff = Item::Handoff {
            from: "claude-code".into(),
            from_model: Some("claude-opus-5-5".into()),
            to: "codex".into(),
            to_model: None,
            from_name: Some("Claude Opus 5.5".into()),
            to_name: None,
        };
        s.append_items("old", [("l", &limit), ("h", &handoff)])
            .unwrap();
        drop(s);
        let s = Store::open(&path).unwrap();
        assert_eq!(s.thread("old").unwrap().unwrap().paused, Some(pause));
        assert_eq!(s.items("old").unwrap(), vec![limit, handoff]);
        s.update_thread("old", |t| t.paused = None).unwrap();
        assert_eq!(s.thread("old").unwrap().unwrap().paused, None);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn worktrees_are_kept_on_threads_and_older_databases_gain_them() {
        let dir = std::env::temp_dir().join(format!("trek-migrate-wt-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("trek.sqlite");
        {
            // A database from before worktrees, with a thread in it.
            let c = Connection::open(&path).unwrap();
            c.execute_batch(SCHEMA).unwrap();
            c.execute(
                "INSERT INTO threads (id, title, agent, effort, hand_holding, source, created_at, updated_at, last_seen_at) VALUES ('old', 'Old', 'claude-code', 'high', 'auto', 'trek', 1, 1, 1)",
                [],
            )
            .unwrap();
        }
        let s = Store::open(&path).unwrap();
        let old = s.thread("old").unwrap().unwrap();
        assert_eq!((old.title.as_str(), old.worktree.as_ref()), ("Old", None));
        let wt = Worktree {
            path: dir.join("worktrees/repo/fix-it"),
            branch: "trek/fix-it".into(),
            base: "main".into(),
        };
        s.update_thread("old", |t| {
            t.cwd = Some(wt.path.clone());
            t.worktree = Some(wt.clone());
        })
        .unwrap();
        drop(s);
        let s = Store::open(&path).unwrap();
        assert_eq!(s.thread("old").unwrap().unwrap().worktree, Some(wt));
        // Leaving the worktree clears all three columns.
        s.update_thread("old", |t| t.worktree = None).unwrap();
        assert_eq!(s.thread("old").unwrap().unwrap().worktree, None);
        drop(s);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn migrations_apply_whole_or_not_at_all() {
        let dir = std::env::temp_dir().join(format!("trek-migrate-lock-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("trek.sqlite");
        let columns = |c: &Connection| -> HashSet<String> {
            c.prepare("SELECT name FROM pragma_table_info('threads')")
                .unwrap()
                .query_map([], |r| r.get(0))
                .unwrap()
                .map(Result::unwrap)
                .collect()
        };
        // An older database that got some of today's columns.
        let c = Connection::open(&path).unwrap();
        c.execute_batch("PRAGMA journal_mode = WAL").unwrap();
        c.execute_batch(SCHEMA).unwrap();
        c.execute_batch("ALTER TABLE threads ADD COLUMN side_of TEXT")
            .unwrap();
        let before = columns(&c);
        // Another process holds the write lock past the busy timeout: opening fails, and none
        // of the steps are applied.
        c.execute_batch("BEGIN IMMEDIATE").unwrap();
        assert!(Store::open(&path).is_err());
        assert_eq!(columns(&c), before);
        c.execute_batch("COMMIT").unwrap();
        // Once it's free, the rest are added around the column that's there already.
        let s = Store::open(&path).unwrap();
        let after = columns(&c);
        assert!(
            THREAD_COLUMNS_ADDED
                .iter()
                .all(|(name, _)| after.contains(*name))
        );
        assert!(s.threads().unwrap().is_empty());
        drop((s, c));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A thread of Muse's saved by a Trek that let it have more is read back at asking first.
    #[test]
    fn muses_threads_are_read_back_held() {
        let s = Store::in_memory().unwrap();
        let full = |muse: bool, allowed: bool| {
            let mut t = (s.create_thread(
                None,
                AgentId::Codex,
                None,
                Effort::High,
                HandHolding::FullAccess,
            ))
            .unwrap();
            (t.from_muse, t.muse_allowed) = (muse, allowed);
            s.save_thread(&t).unwrap();
            t.id
        };
        let (its, mine) = (full(true, false), full(false, false));
        let allowed = full(true, true);
        let all = s.threads().unwrap();
        let level = |id: &str| all.iter().find(|t| t.id == id).unwrap().hand_holding;
        assert_eq!(level(&its), HandHolding::Supervised);
        assert_eq!(level(&mine), HandHolding::FullAccess);
        assert_eq!(level(&allowed), HandHolding::FullAccess);
    }

    /// Threads made before `kept_from_muse` was kept, by what's recorded of where they came from.
    #[test]
    fn threads_made_from_what_muse_isnt_to_see_are_found_in_an_older_database() {
        let dir = std::env::temp_dir().join(format!("trek-kept-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("trek.sqlite");
        let s = Store::open(&path).unwrap();
        let make = |title: &str, change: &dyn Fn(&mut Thread)| {
            let mut t =
                (s.create_thread(None, AgentId::Codex, None, Effort::High, HandHolding::Auto))
                    .unwrap();
            t.title = title.into();
            change(&mut t);
            s.save_thread(&t).unwrap();
            t.id
        };
        let mine = make("Mine", &|_| {});
        let imported = make("Imported", &|t| t.imported_title = Some("Imported".into()));
        let from = |source: &str| {
            let source = source.to_string();
            move |t: &mut Thread| t.continued_from = Some(source.clone())
        };
        let started = |source: &str| {
            let source = source.to_string();
            move |t: &mut Thread| t.started_by = Some(source.clone())
        };
        make("Mine, handed on", &from(&mine));
        make("Mine, started", &started(&mine));
        let handed = make("Imported, handed on", &from(&imported));
        make("Imported, handed on, started", &started(&handed));
        make("Of one that's gone", &from("gone"));
        make("Mine (fork)", &|_| {});
        drop(s);
        let c = Connection::open(&path).unwrap();
        c.execute_batch("ALTER TABLE threads DROP COLUMN kept_from_muse")
            .unwrap();
        drop(c);
        let s = Store::open(&path).unwrap();
        let mut seen: Vec<String> = (s.threads().unwrap().into_iter())
            .filter(|t| !t.kept_from_muse)
            .map(|t| t.title)
            .collect();
        seen.sort();
        assert_eq!(seen, ["Mine", "Mine, handed on", "Mine, started"]);
        // Once: one the user has since named so isn't taken for a fork.
        let mut t = (s.threads().unwrap().into_iter())
            .find(|t| t.id == mine)
            .unwrap();
        t.title = "Mine (fork)".into();
        s.save_thread(&t).unwrap();
        drop(s);
        let s = Store::open(&path).unwrap();
        assert!(!s.thread(&mine).unwrap().unwrap().kept_from_muse);
        drop(s);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn treks_own_worktrees_belong_to_their_main_checkout() {
        let dir = std::env::temp_dir().join(format!("trek-root-{}", uuid::Uuid::new_v4()));
        let trek = dir.join("worktrees");
        let main = dir.join("repo");
        let linked = |name: &str, at: &Path| {
            std::fs::create_dir_all(main.join(".git/worktrees").join(name)).unwrap();
            std::fs::create_dir_all(at.join("src")).unwrap();
            std::fs::write(
                main.join(".git/worktrees").join(name).join("commondir"),
                "../..\n",
            )
            .unwrap();
            std::fs::write(
                at.join(".git"),
                format!(
                    "gitdir: {}\n",
                    main.join(".git/worktrees").join(name).display()
                ),
            )
            .unwrap();
        };
        let (ours, theirs) = (trek.join("repo/fix-it"), dir.join("elsewhere/linked"));
        linked("fix-it", &ours);
        linked("linked", &theirs);
        assert_eq!(project_root_in(&ours.join("src"), &trek), main);
        assert_eq!(project_root_in(&main, &trek), main);
        // One the user made themselves opens as its own project.
        assert_eq!(project_root_in(&theirs.join("src"), &trek), theirs);
        // A submodule's `.git` file has no `commondir`: it's a project of its own, even in there.
        std::fs::create_dir_all(main.join(".git/modules/sub")).unwrap();
        std::fs::create_dir_all(ours.join("sub")).unwrap();
        std::fs::write(
            ours.join("sub/.git"),
            format!("gitdir: {}\n", main.join(".git/modules/sub").display()),
        )
        .unwrap();
        assert_eq!(project_root_in(&ours.join("sub"), &trek), ours.join("sub"));
        let _ = std::fs::remove_dir_all(dir);
    }

    fn imported(id: &str, title: &str) -> ImportedThread {
        ImportedThread {
            source: ThreadSource::ClaudeCode,
            native_id: id.into(),
            title: title.into(),
            cwd: None,
            branch: None,
            model: None,
            effort: None,
            created_at: 1,
            updated_at: 10,
            additions: 0,
            deletions: 0,
            skip: None,
            legacy_title: None,
        }
    }

    fn by_native(s: &Store, id: &str) -> Thread {
        s.with(|c| {
            c.query_row(
                &format!(
                    "SELECT {} FROM threads WHERE native_id = ?1",
                    Store::THREAD_COLS
                ),
                [id],
                Store::row_to_thread,
            )
        })
        .unwrap()
    }

    #[test]
    fn an_imported_thread_trek_takes_over_drops_the_imported_branch() {
        let s = Store::in_memory().unwrap();
        s.upsert_imported(&[ImportedThread {
            branch: Some("feature".into()),
            ..imported("a", "fix the login bug")
        }])
        .unwrap();
        let mut t = by_native(&s, "a");
        assert_eq!(t.branch.as_deref(), Some("feature"));
        t.become_trek_thread();
        assert_eq!((t.source, t.branch), (ThreadSource::Trek, None));
        // A thread that was Trek's all along keeps the branch it committed to.
        t.branch = Some("feature".into());
        t.become_trek_thread();
        assert_eq!(t.branch.as_deref(), Some("feature"));
    }

    #[test]
    fn an_imported_session_starts_at_the_users_level_not_looser() {
        let s = Store::in_memory().unwrap();
        s.upsert_imported(&[imported("first", "x")]).unwrap();
        let level = |id: &str| {
            s.threads()
                .unwrap()
                .into_iter()
                .find(|t| t.native_id.as_deref() == Some(id))
                .unwrap()
                .hand_holding
        };
        assert_eq!(
            level("first"),
            HandHolding::Supervised,
            "until the app says"
        );
        s.set_import_level(HandHolding::Auto);
        s.upsert_imported(&[imported("second", "x")]).unwrap();
        assert_eq!(level("second"), HandHolding::Auto);
        s.set_import_level(HandHolding::Supervised);
        let kept = s.keep_imported(&imported("third", "x")).unwrap();
        assert_eq!(kept.hand_holding, HandHolding::Supervised);
        // A thread already in keeps what the user set it to.
        assert_eq!(level("second"), HandHolding::Auto);
    }

    #[test]
    fn imports_retitle_unless_the_user_renamed() {
        let s = Store::in_memory().unwrap();
        let out = s
            .upsert_imported(&[
                imported("a", "fix the login bug"),
                imported("b", "add dark mode"),
            ])
            .unwrap();
        assert!(out.iter().all(|o| o.added));
        s.update_thread(&by_native(&s, "b").id, |t| t.title = "Theme work".into())
            .unwrap();
        let out = s
            .upsert_imported(&[
                imported("a", "Login redirect loop fix"),
                imported("b", "Dark mode toggle"),
            ])
            .unwrap();
        assert_eq!(
            out.iter().map(|o| o.retitled).collect::<Vec<_>>(),
            [true, false]
        );
        assert_eq!(by_native(&s, "a").title, "Login redirect loop fix");
        assert_eq!(by_native(&s, "b").title, "Theme work");
        // Nothing changed: nothing written.
        assert_eq!(
            s.upsert_imported(&[imported("a", "Login redirect loop fix")])
                .unwrap(),
            [Upserted::default()]
        );
    }

    #[test]
    fn threads_from_older_imports_are_retitled_by_their_old_title() {
        let s = Store::in_memory().unwrap();
        s.upsert_imported(&[imported("auto", "x"), imported("mine", "x")])
            .unwrap();
        // As earlier versions left them: no imported title on record.
        for (id, title) in [
            ("auto", "Base directory for this skill: /tmp/skills/review"),
            ("mine", "Stadium work"),
        ] {
            s.update_thread(&by_native(&s, id).id, |t| {
                t.title = title.into();
                t.imported_title = None;
            })
            .unwrap();
        }
        let legacy = |id: &str| ImportedThread {
            legacy_title: Some("Base directory for this skill: /tmp/skills/review".into()),
            ..imported(id, "Stadium camera fix")
        };
        s.upsert_imported(&[legacy("auto"), legacy("mine")])
            .unwrap();
        assert_eq!(by_native(&s, "auto").title, "Stadium camera fix");
        assert_eq!(by_native(&s, "mine").title, "Stadium work");
        assert_eq!(
            by_native(&s, "mine").imported_title.as_deref(),
            Some("Stadium camera fix")
        );
        // Nothing on record about its old title: what it's called now may be the user's.
        s.update_thread(&by_native(&s, "auto").id, |t| {
            t.title = "My own name".into();
            t.imported_title = None;
        })
        .unwrap();
        assert!(
            !s.upsert_imported(&[imported("auto", "New auto title")])
                .unwrap()[0]
                .retitled
        );
        assert_eq!(by_native(&s, "auto").title, "My own name");
    }

    #[test]
    fn helper_sessions_are_never_added_and_old_ones_are_archived() {
        let s = Store::in_memory().unwrap();
        let skip = |id: &str| ImportedThread {
            skip: Some(crate::import::Skip::TempDir),
            ..imported(id, "say ok")
        };
        assert_eq!(
            s.upsert_imported(&[skip("new")]).unwrap(),
            [Upserted {
                left_out: true,
                ..Default::default()
            }]
        );
        assert!(s.threads().unwrap().is_empty());
        s.upsert_imported(&[
            imported("old", "say ok"),
            imported("pinned", "say ok"),
            imported("used", "say ok"),
        ])
        .unwrap();
        s.update_thread(&by_native(&s, "pinned").id, |t| t.pinned_at = Some(5))
            .unwrap();
        s.append_items(
            &by_native(&s, "used").id,
            [(
                "u1",
                &Item::User {
                    text: "keep going".into(),
                    images: vec![],
                    at: None,
                    resume: None,
                    aside: false,
                },
            )],
        )
        .unwrap();
        let out = s
            .upsert_imported(&[skip("old"), skip("pinned"), skip("used")])
            .unwrap();
        // Threads the user pinned or continued in Trek stay.
        assert_eq!(
            out.iter()
                .map(|o| (o.hidden, o.left_out))
                .collect::<Vec<_>>(),
            [(true, true), (false, false), (false, false)]
        );
        let old = by_native(&s, "old");
        assert!(old.archived_at.is_some() && old.import_hidden.as_deref() == Some("temp-dir"));
        // Still left out on the next import; a thread the user archived isn't the import's doing.
        s.update_thread(&by_native(&s, "used").id, |t| t.archived_at = Some(6))
            .unwrap();
        let out = s.upsert_imported(&[skip("old"), skip("used")]).unwrap();
        assert_eq!(
            out.iter().map(|o| o.left_out).collect::<Vec<_>>(),
            [true, false]
        );
        // A fork continued since: back in the sidebar. A thread the user archived stays archived.
        s.update_thread(&by_native(&s, "pinned").id, |t| t.archived_at = Some(7))
            .unwrap();
        let out = s
            .upsert_imported(&[imported("old", "say ok"), imported("pinned", "say ok")])
            .unwrap();
        assert_eq!(
            out.iter().map(|o| o.restored).collect::<Vec<_>>(),
            [true, false]
        );
        assert!(by_native(&s, "old").archived_at.is_none());
        assert!(by_native(&s, "pinned").archived_at.is_some());
    }

    #[test]
    fn threads_whose_session_was_deleted_are_archived() {
        let s = Store::in_memory().unwrap();
        s.upsert_imported(&[
            imported("here", "t"),
            imported("deleted", "t"),
            imported("continued", "t"),
        ])
        .unwrap();
        s.append_items(
            &by_native(&s, "continued").id,
            [(
                "c1",
                &Item::Assistant {
                    text: "kept in Trek".into(),
                },
            )],
        )
        .unwrap();
        let known = HashSet::from(["here".to_string()]);
        assert_eq!(s.hide_missing(ThreadSource::ClaudeCode, &known).unwrap(), 1);
        assert_eq!(
            by_native(&s, "deleted").import_hidden.as_deref(),
            Some(crate::import::DELETED)
        );
        assert!(by_native(&s, "continued").archived_at.is_none());
        // Other sources' threads aren't judged by this source's history.
        assert_eq!(
            s.hide_missing(ThreadSource::Codex, &HashSet::new())
                .unwrap(),
            0
        );
        // Back on disk (restored from a backup): back in the sidebar.
        assert!(s.upsert_imported(&[imported("deleted", "t")]).unwrap()[0].restored);
    }

    #[test]
    fn threads_the_user_deleted_stay_out() {
        let s = Store::in_memory().unwrap();
        s.upsert_imported(&[imported("gone", "t")]).unwrap();
        s.update_thread(&by_native(&s, "gone").id, |t| {
            t.archived_at = Some(3);
            t.import_hidden = Some(crate::import::REMOVED.into());
        })
        .unwrap();
        assert!(s.archived_threads(10).unwrap().is_empty());
        assert!(
            s.imported_native_ids(ThreadSource::ClaudeCode)
                .unwrap()
                .is_empty()
        );
        // Found again, as a conversation or not: no import brings it back.
        let skipped = ImportedThread {
            skip: Some(crate::import::Skip::OneShotRun),
            ..imported("gone", "t")
        };
        assert_eq!(
            s.upsert_imported(&[imported("gone", "t"), skipped])
                .unwrap(),
            [Upserted::default(), Upserted::default()]
        );
        let t = by_native(&s, "gone");
        assert!(
            t.archived_at.is_some() && t.import_hidden.as_deref() == Some(crate::import::REMOVED)
        );
    }

    #[test]
    fn sessions_shown_anyway_stay() {
        let s = Store::in_memory().unwrap();
        let skip = |id: &str| ImportedThread {
            skip: Some(crate::import::Skip::OneShotRun),
            ..imported(id, "Reply with OK")
        };
        // Archived by an import: brought back.
        s.upsert_imported(&[imported("a", "Reply with OK")])
            .unwrap();
        s.upsert_imported(&[skip("a")]).unwrap();
        let kept = s.keep_imported(&skip("a")).unwrap();
        assert_eq!(kept.id, by_native(&s, "a").id);
        // Never added: added now.
        s.upsert_imported(&[skip("b")]).unwrap();
        s.keep_imported(&skip("b")).unwrap();
        for id in ["a", "b"] {
            let t = by_native(&s, id);
            assert!(
                t.archived_at.is_none() && t.import_kept && t.import_hidden.is_none(),
                "{id}"
            );
        }
        // Later imports leave them be.
        assert_eq!(
            s.upsert_imported(&[skip("a"), skip("b")]).unwrap(),
            [Upserted::default(), Upserted::default()]
        );
        assert_eq!(s.threads().unwrap().len(), 2);
    }

    #[test]
    fn imports_revisit_threads_they_hold_however_old() {
        let s = Store::in_memory().unwrap();
        s.upsert_imported(&[
            imported("shown", "t"),
            imported("helper", "t"),
            imported("archived", "t"),
        ])
        .unwrap();
        s.upsert_imported(&[ImportedThread {
            skip: Some(crate::import::Skip::TempDir),
            ..imported("helper", "t")
        }])
        .unwrap();
        s.update_thread(&by_native(&s, "archived").id, |t| t.archived_at = Some(3))
            .unwrap();
        let held = s.imported_native_ids(ThreadSource::ClaudeCode).unwrap();
        // Shown ones and ones the import archived (they may need bringing back); not ones the user archived.
        assert_eq!(
            held,
            HashSet::from(["shown".to_string(), "helper".to_string()])
        );
        assert!(
            s.imported_native_ids(ThreadSource::Codex)
                .unwrap()
                .is_empty()
        );
    }

    /// OpenCode opens a session only in the folder it's in now.
    #[test]
    fn an_opencode_session_moved_to_another_folder_is_followed_until_continued_here() {
        let s = Store::in_memory().unwrap();
        let dir = std::env::temp_dir().join(format!("trek-moved-{}", uuid::Uuid::new_v4()));
        let folder = |name: &str| {
            let p = dir.join(name);
            std::fs::create_dir_all(&p).unwrap();
            p
        };
        let at = |cwd: &Path| ImportedThread {
            source: ThreadSource::OpenCode,
            cwd: Some(cwd.to_path_buf()),
            ..imported("moved", "t")
        };
        let (one, two, three) = (folder("one"), folder("two"), folder("three"));
        s.upsert_imported(&[at(&one)]).unwrap();
        let first = by_native(&s, "moved");
        s.upsert_imported(&[at(&two)]).unwrap();
        let t = by_native(&s, "moved");
        assert_eq!(t.cwd.as_deref(), Some(two.as_path()));
        assert!(t.project_id.is_some() && t.project_id != first.project_id);
        // A folder that isn't there is nowhere to go.
        s.upsert_imported(&[at(&dir.join("gone"))]).unwrap();
        assert_eq!(by_native(&s, "moved").cwd.as_deref(), Some(two.as_path()));
        let said = Item::Assistant {
            text: "here".into(),
        };
        s.append_items(&t.id, [("a1", &said)]).unwrap();
        s.upsert_imported(&[at(&three)]).unwrap();
        assert_eq!(by_native(&s, "moved").cwd.as_deref(), Some(two.as_path()));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn imported_activity_moves_threads_without_making_them_unread() {
        let s = Store::in_memory().unwrap();
        s.upsert_imported(&[imported("a", "t")]).unwrap();
        s.upsert_imported(&[ImportedThread {
            updated_at: 50,
            ..imported("a", "t")
        }])
        .unwrap();
        let t = by_native(&s, "a");
        assert_eq!((t.updated_at, t.last_seen_at), (50, 50));
        // A later import that knows better (the last message, not the file's modified time)
        // moves it back down, until it's continued here.
        s.upsert_imported(&[ImportedThread {
            updated_at: 30,
            ..imported("a", "t")
        }])
        .unwrap();
        assert_eq!(by_native(&s, "a").updated_at, 30);
        s.append_items(
            &t.id,
            [(
                "u1",
                &Item::Assistant {
                    text: "here".into(),
                },
            )],
        )
        .unwrap();
        s.upsert_imported(&[ImportedThread {
            updated_at: 20,
            ..imported("a", "t")
        }])
        .unwrap();
        assert_eq!(by_native(&s, "a").updated_at, 30);
    }

    #[test]
    fn auto_settle_waits_for_idle_and_seen() {
        let mut t = thread();
        let later = t.updated_at + 4 * 86_400_000;
        assert!(t.should_auto_settle(later, 3));
        t.updated_at += 1; // unseen
        assert!(!t.should_auto_settle(later, 3));
    }

    #[test]
    fn auto_settle_skips_never_settle_pinned_busy_and_off() {
        const DAY: i64 = 86_400_000;
        let base = thread();
        let later = base.updated_at + 4 * DAY;
        assert!(!base.should_auto_settle(later, 0), "0 days is Never");
        assert!(
            !base.should_auto_settle(base.updated_at + 3 * DAY, 3),
            "not yet"
        );
        assert!(
            !Thread {
                never_settle: true,
                ..base.clone()
            }
            .should_auto_settle(later, 3)
        );
        assert!(
            !Thread {
                pinned_at: Some(1),
                ..base.clone()
            }
            .should_auto_settle(later, 3)
        );
        assert!(
            !Thread {
                settled_at: Some(1),
                ..base.clone()
            }
            .should_auto_settle(later, 3)
        );
        for state in [RunState::Working, RunState::NeedsYou, RunState::Failed] {
            assert!(
                !Thread {
                    run_state: state,
                    ..base.clone()
                }
                .should_auto_settle(later, 3),
                "{state:?}"
            );
        }
    }

    #[test]
    fn auto_settle_waits_from_the_last_look() {
        const DAY: i64 = 86_400_000;
        let base = thread();
        // Last active 10 days ago, looked at (or moved back to the inbox) a day ago.
        let looked = Thread {
            updated_at: base.updated_at - 10 * DAY,
            last_seen_at: base.updated_at - DAY,
            ..base
        };
        assert!(!looked.should_auto_settle(looked.last_seen_at + 2 * DAY, 3));
        assert!(looked.should_auto_settle(looked.last_seen_at + 3 * DAY + 1, 3));
    }

    #[test]
    fn a_settled_failure_no_longer_needs_the_user_but_is_still_a_failure() {
        let now = now_ms();
        let failed = Thread {
            run_state: RunState::Failed,
            ..thread()
        };
        assert!(failed.needs_you());
        let settled = Thread {
            settled_at: Some(now),
            ..failed.clone()
        };
        assert!(!settled.needs_you());
        assert_eq!(settled.section(now), Some(Section::Settled));
        // A settled thread that asks again is back in the inbox.
        assert_eq!(
            Thread {
                run_state: RunState::NeedsYou,
                ..settled
            }
            .section(now),
            Some(Section::Inbox)
        );
    }

    #[test]
    fn snoozed_threads_wake_into_the_inbox_and_get_the_full_wait_again() {
        const DAY: i64 = 86_400_000;
        let base = thread();
        let wake = base.updated_at + 7 * DAY;
        let snoozed = Thread {
            snoozed_until: Some(wake),
            ..base.clone()
        };
        // Asleep: in Snoozed, and never settled meanwhile, however old its last activity.
        assert_eq!(snoozed.section(wake - 1), Some(Section::Snoozed));
        assert!(!snoozed.should_auto_settle(wake - 1, 3));
        // Awake: back in the inbox, with the whole wait ahead of it.
        assert_eq!(snoozed.section(wake), Some(Section::Inbox));
        assert!(!snoozed.should_auto_settle(wake + 2 * DAY, 3));
        assert!(snoozed.should_auto_settle(wake + 3 * DAY + 1, 3));
        // One that needs the user raises its hand while snoozed.
        assert_eq!(
            Thread {
                run_state: RunState::NeedsYou,
                ..snoozed.clone()
            }
            .section(wake - 1),
            Some(Section::Inbox)
        );
        // A settled thread snoozed by an earlier build stays settled when it wakes.
        assert_eq!(
            Thread {
                settled_at: Some(1),
                ..snoozed
            }
            .section(wake),
            Some(Section::Settled)
        );
    }

    #[test]
    fn imports_repair_models_kept_as_raw_json() {
        let s = Store::in_memory().unwrap();
        let with_model = |id: &str, model: &str| ImportedThread {
            model: Some(model.into()),
            ..imported(id, "t")
        };
        s.upsert_imported(&[
            with_model(
                "a",
                r#"{"id":"deepseek-v4-flash-free","providerID":"opencode"}"#,
            ),
            with_model("b", "gpt-4.1"),
        ])
        .unwrap();
        s.update_thread(&by_native(&s, "b").id, |t| {
            t.model = Some("picked-in-trek".into())
        })
        .unwrap();
        s.upsert_imported(&[
            with_model("a", "opencode/deepseek-v4-flash-free"),
            with_model("b", "github-copilot/gpt-4.1"),
        ])
        .unwrap();
        assert_eq!(
            by_native(&s, "a").model.as_deref(),
            Some("opencode/deepseek-v4-flash-free")
        );
        // A model that isn't raw JSON is the thread's own (possibly picked in Trek): it stays.
        assert_eq!(by_native(&s, "b").model.as_deref(), Some("picked-in-trek"));
    }

    #[test]
    fn reviews_and_editor_chats_are_kept_until_they_go() {
        let s = Store::in_memory().unwrap();
        let t = s
            .create_thread(None, AgentId::Codex, None, Effort::High, HandHolding::Auto)
            .unwrap();
        s.set_review(&t.id, Some("{\"start\":\"u1\"}")).unwrap();
        assert_eq!(
            s.reviews().unwrap(),
            vec![(t.id.clone(), "{\"start\":\"u1\"}".to_string())]
        );
        s.set_review(&t.id, None).unwrap();
        assert!(s.reviews().unwrap().is_empty());
        s.set_review(&t.id, Some("{}")).unwrap();
        s.delete_thread(&t.id).unwrap();
        assert!(
            s.reviews().unwrap().is_empty(),
            "a deleted thread's review goes with it"
        );
        let t = s
            .create_thread(None, AgentId::Codex, None, Effort::High, HandHolding::Auto)
            .unwrap();
        s.set_review_notes(&t.id, Some("{\"drafts\":[]}")).unwrap();
        s.set_review_notes("dir:/p", Some("{}")).unwrap();
        assert_eq!(s.review_notes().unwrap().len(), 2);
        s.set_review_notes("dir:/p", None).unwrap();
        s.delete_thread(&t.id).unwrap();
        assert!(
            s.review_notes().unwrap().is_empty(),
            "a deleted thread's comments go with it"
        );
        assert_eq!(s.ide_chats("/p").unwrap(), None);
        s.set_ide_chats("/p", "[1]").unwrap();
        s.set_ide_chats("/p", "[2]").unwrap();
        assert_eq!(s.ide_chats("/p").unwrap().as_deref(), Some("[2]"));
    }

    #[test]
    fn the_notes_a_thread_was_told_are_kept_until_it_goes() {
        let s = Store::in_memory().unwrap();
        let t = s
            .create_thread(None, AgentId::Codex, None, Effort::High, HandHolding::Auto)
            .unwrap();
        assert_eq!(s.told_notes(&t.id).unwrap(), None);
        s.set_told_notes(&t.id, "Verify with ./app check.").unwrap();
        s.set_told_notes(&t.id, "Verify with ./app check --json.")
            .unwrap();
        assert_eq!(
            s.told_notes(&t.id).unwrap().as_deref(),
            Some("Verify with ./app check --json.")
        );
        s.delete_thread(&t.id).unwrap();
        assert_eq!(s.told_notes(&t.id).unwrap(), None);
    }

    #[test]
    fn a_threads_last_context_report_is_kept_until_it_goes() {
        let s = Store::in_memory().unwrap();
        let t = s
            .create_thread(None, AgentId::Codex, None, Effort::High, HandHolding::Auto)
            .unwrap();
        assert_eq!(s.context(&t.id).unwrap(), None);
        s.set_context(&t.id, 12_000, 200_000).unwrap();
        s.set_context(&t.id, 42_300, 200_000).unwrap();
        assert_eq!(s.context(&t.id).unwrap(), Some((42_300, 200_000)));
        s.delete_thread(&t.id).unwrap();
        assert_eq!(s.context(&t.id).unwrap(), None);
    }

    #[test]
    fn turns_left_open_by_a_quit_are_closed_at_launch() {
        let s = Store::in_memory().unwrap();
        let open = |state: RunState| {
            let mut t = s
                .create_thread(
                    None,
                    AgentId::ClaudeCode,
                    None,
                    Effort::High,
                    HandHolding::Auto,
                )
                .unwrap();
            t.run_state = state;
            s.save_thread(&t).unwrap();
            t.id
        };
        let (working, asking, failed, idle, imported) = (
            open(RunState::Working),
            open(RunState::NeedsYou),
            open(RunState::Failed),
            open(RunState::Idle),
            open(RunState::Working),
        );
        let user = Item::User {
            text: "run the migrations".into(),
            images: vec![],
            at: Some(1),
            resume: None,
            aside: false,
        };
        let empty_thought = Item::Reasoning { text: " ".into() };
        let partial = said("The schema change needs");
        let tool = |status| Item::Tool {
            id: "t1".into(),
            title: "Bash".into(),
            detail: "make migrate".into(),
            output: String::new(),
            status,
        };
        let running = tool(ToolStatus::Running);
        s.append_items(
            &working,
            [
                ("u", &user),
                ("r", &empty_thought),
                ("p", &partial),
                ("t", &running),
            ],
        )
        .unwrap();
        s.append_items(&asking, [("u2", &user)]).unwrap();

        let mut closed = s.close_interrupted_turns().unwrap();
        closed.sort();
        let mut expected = vec![working.clone(), asking.clone(), imported.clone()];
        expected.sort();
        assert_eq!(closed, expected);
        for id in [&working, &asking, &imported] {
            let t = s.thread(id).unwrap().unwrap();
            assert_eq!(t.run_state, RunState::Idle);
            assert!(t.is_unseen(), "how it ended is news");
        }
        assert_eq!(
            s.thread(&failed).unwrap().unwrap().run_state,
            RunState::Failed,
            "a failure still needs the user"
        );
        assert!(
            !s.thread(&idle).unwrap().unwrap().is_unseen(),
            "nothing happened to an idle one"
        );
        let notice = Item::Notice {
            text: interrupted_by_quit(),
        };
        assert_eq!(
            s.items(&working).unwrap(),
            vec![
                user.clone(),
                partial,
                // Cut off, not failed: what it would have done isn't known.
                tool(ToolStatus::Interrupted),
                notice.clone()
            ]
        );
        assert_eq!(s.items(&asking).unwrap(), vec![user, notice]);
        // No stored transcript (history still in the agent's files): nothing is added.
        assert!(s.items(&imported).unwrap().is_empty());
        assert!(s.items(&idle).unwrap().is_empty());
        assert!(
            s.close_interrupted_turns().unwrap().is_empty(),
            "closed once"
        );
    }

    #[test]
    fn a_call_that_ended_is_recorded_for_what_it_was() {
        let ended = ToolStatus::ended;
        assert_eq!(ended(true, "ok"), ToolStatus::Done);
        assert_eq!(ended(false, "exit code 1"), ToolStatus::Failed);
        assert_eq!(ended(false, ""), ToolStatus::Failed);
        // The user saying no, in every agent's words.
        for said in [
            "The user declined this action.",
            "The user doesn't want to proceed with this tool use. The tool use was rejected (eg. if it was a file edit, the new_string was NOT written to the file).",
            "The user rejected permission to use this specific tool call.",
            "Tool execution was rejected: User rejected this tool call",
            "User rejected this tool call",
            "Permission denied by user",
            "Not run: the user declined the call before it and replied",
            "{\"message\":\"The user rejected this tool call.\",\"code\":\"rejected\"}",
            "The user isn't ready to approve this plan and wants to keep planning.",
            "  The user declined this action.",
        ] {
            assert_eq!(ended(false, said), ToolStatus::Denied, "{said}");
        }
        // A permission rule the user set stopping the call is their no too.
        use crate::permission_rules::{PermissionRule, RuleAction, RuleKind, refusal};
        let ruled = refusal(&PermissionRule::new(
            RuleKind::Command,
            "rm",
            RuleAction::Deny,
        ));
        assert_eq!(ended(false, &ruled), ToolStatus::Denied, "{ruled}");
        let rule = PermissionRule::new(RuleKind::Command, "rm", RuleAction::Deny);
        let call = crate::permission_rules::Call::command("Bash", "$X y");
        let unsure = crate::permission_rules::decide(std::slice::from_ref(&rule), &call, None)
            .map(|v| crate::permission_rules::refusal_for(&rule, &v))
            .unwrap_or_default();
        assert_eq!(ended(false, &unsure), ToolStatus::Denied, "{unsure}");
        // So is one that stops a line for its length. One of Trek's own is nobody's no.
        let long = format!("{}gh pr view 1", "nice ".repeat(5000));
        let call = crate::permission_rules::Call::command("Bash", &long);
        let own = crate::permission_rules::built_in().remove(0);
        for (rule, status) in [(rule, ToolStatus::Denied), (own, ToolStatus::Failed)] {
            let v = crate::permission_rules::decide(std::slice::from_ref(&rule), &call, None)
                .expect("refused");
            let said = crate::permission_rules::refusal_for(&rule, &v);
            assert!(v.too_long && said.contains("too long"), "{said}");
            assert_eq!(ended(false, &said), status, "{said}");
        }
        // Words like those inside a failure's output (a grep that found them) aren't a no.
        assert_eq!(
            ended(false, "src/a.rs:3: \"The user declined this action.\""),
            ToolStatus::Failed
        );
        // Stopped so the user's message was read now: cut off, neither failed nor refused.
        assert_eq!(ended(false, STOPPED_TO_READ), ToolStatus::Interrupted);
        // A sub-agent started in the background: its launch went well, however it's flagged.
        let launched =
            "Async agent launched successfully. (This tool result is internal metadata.)";
        assert_eq!(ended(false, launched), ToolStatus::Done);
        assert!(launched_in_background(launched));
        assert!(ToolStatus::Interrupted.fell_short() && ToolStatus::Denied.fell_short());
        assert!(!ToolStatus::Done.fell_short() && !ToolStatus::Running.fell_short());
        // Stored as its name, so a store read by an older Trek shows the row's text as unreadable
        // rather than as something it isn't.
        assert_eq!(
            serde_json::to_value(ToolStatus::Interrupted).unwrap(),
            serde_json::json!("interrupted")
        );
    }
}
