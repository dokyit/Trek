//! Rows that can't be read: a damaged disk, another program or a newer Trek left something in one
//! that isn't what its column holds. The others are read all the same. The row stays in the
//! database as it is, the log says which it was (never what's in it), and the user hears once of
//! what is theirs and missing.

use super::{Store, Thread, lock};
use anyhow::Result;
use rusqlite::types::Type;
use rusqlite::{MappedRows, Row};
use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};

/// A message's `data` where it's whole: SQLite ends a query at one it can't take apart.
pub(super) const DATA: &str = "CASE WHEN json_valid(i.data) THEN i.data END";

/// What a row's own key has before it once the row was put aside: it can't be read, and something new
/// was to be saved under that key. Eight digits and a colon follow.
const SPARE: &str = "unread:";

/// A key for what's kept under `key` and can't be read, that nothing else is saved under.
pub fn spare_key(key: &str) -> String {
    let n = uuid::Uuid::new_v4().simple().to_string();
    format!("{SPARE}{}:{}", &n[..8], own_key(key))
}

/// The key a row had before it was put aside, or `key` itself.
pub fn own_key(key: &str) -> &str {
    let spare = key.strip_prefix(SPARE).and_then(|rest| rest.get(9..));
    spare.unwrap_or(key)
}

/// `own_key` of the column that takes the place of `{key}`.
pub(super) const OWN: &str =
    "CASE WHEN substr({key}, 1, 7) = 'unread:' THEN substr({key}, 17) ELSE {key} END";

/// What of the user's can be missing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Lost {
    Thread,
    Project,
    Message,
    /// The comments on a review, not sent yet.
    Comments,
}

impl Lost {
    fn name(self) -> &'static str {
        match self {
            Lost::Thread => "thread",
            Lost::Project => "project",
            Lost::Message => "message",
            Lost::Comments => "set of review comments",
        }
    }

    fn many(self, n: usize) -> String {
        match (self, n) {
            (_, 1) => format!("1 saved {}", self.name()),
            (Lost::Comments, _) => format!("{n} saved sets of review comments"),
            _ => format!("{n} saved {}s", self.name()),
        }
    }
}

/// What this run couldn't read, by its table and its row's number there: its id may be what's damaged.
pub(super) type Missing = Arc<Mutex<BTreeSet<(Lost, String)>>>;

/// Say `line` in the log, once a run: the lists are read again and again.
fn log_once(line: String) {
    static SAID: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());
    let mut said = lock(&SAID);
    if said.len() < 1000 && !said.contains(&line) {
        tracing::warn!("{line}");
        said.insert(line);
    }
}

/// Whether `e` is about one value in a row, and not the database itself. Which column, without
/// what's in it: other errors of this kind may quote it.
fn of_a_value(e: &rusqlite::Error) -> Option<String> {
    use rusqlite::Error::*;
    match e {
        InvalidColumnType(_, name, kind) => Some(format!("its {name} is {kind}")),
        FromSqlConversionFailure(..) | IntegralValueOutOfRange(..) | Utf8Error(..) => {
            Some("a value in it isn't what Trek saves".into())
        }
        _ => None,
    }
}

pub(super) fn is_of_a_value(e: &rusqlite::Error) -> bool {
    of_a_value(e).is_some()
}

/// The text in column `i`, or nothing where the column holds something else: for a row whose being
/// there says something by itself.
pub(super) fn or_empty(row: &Row, i: usize) -> rusqlite::Result<String> {
    match row.get(i) {
        Err(e) if is_of_a_value(&e) => Ok(String::new()),
        text => text,
    }
}

/// The JSON in column `i`.
pub(super) fn json<T: serde::de::DeserializeOwned>(row: &Row, i: usize) -> rusqlite::Result<T> {
    let text: String = row.get(i)?;
    serde_json::from_str(&text)
        .map_err(|e| rusqlite::Error::FromSqlConversionFailure(i, Type::Text, Box::new(e)))
}

/// What `e` says, without anything out of the database.
pub(super) fn kind(e: &anyhow::Error) -> String {
    match e.downcast_ref::<rusqlite::Error>().map(of_a_value) {
        Some(Some(why)) => why,
        _ => format!("{e:#}"),
    }
}

/// All of `rows` that can be read, for a list the user doesn't see as such. `what` is one of them,
/// for the log.
pub(super) fn whole<T, F, C>(rows: MappedRows<'_, F>, what: &str) -> rusqlite::Result<C>
where
    F: FnMut(&Row<'_>) -> rusqlite::Result<T>,
    C: FromIterator<T>,
{
    rows.filter_map(|row| match row {
        Err(e) => match of_a_value(&e) {
            Some(why) => {
                log_once(format!("{what} in the database is left out: {why}"));
                None
            }
            None => Some(Err(e)),
        },
        row => Some(row),
    })
    .collect()
}

impl Store {
    /// All of `rows` that can be read, for a list of the user's own things. They're `table`'s, with
    /// each row's number there as `row`.
    pub(super) fn readable<T>(
        &self,
        mut rows: rusqlite::Rows,
        table: &str,
        what: Lost,
        read: impl Fn(&Row) -> rusqlite::Result<T>,
    ) -> rusqlite::Result<Vec<T>> {
        let mut out = vec![];
        while let Some(row) = rows.next()? {
            match read(row) {
                Ok(value) => out.push(value),
                Err(e) => {
                    let why = of_a_value(&e).ok_or(e)?;
                    self.left_out(what, table, row.get("row")?, &why);
                }
            }
        }
        Ok(out)
    }

    /// [`Self::readable`] for threads: `THREAD_COLS`, then the row's number.
    pub(super) fn readable_threads(&self, rows: rusqlite::Rows) -> rusqlite::Result<Vec<Thread>> {
        self.readable(rows, "threads", Lost::Thread, Store::row_to_thread)
    }

    /// The `what` in row `row` of `table` can't be read (`why`, without its text), so it isn't shown.
    pub(super) fn left_out(&self, what: Lost, table: &str, row: i64, why: &str) {
        let place = format!("{table} {row}");
        log_once(format!("{place} is left out: {why}"));
        lock(&self.missing).insert((what, place));
    }

    /// What to tell the user of what's missing, if they haven't been told of it. A newer Trek's
    /// rows are another matter, which they hear of at launch.
    pub fn tell_unread(&self) -> Option<String> {
        if self.newer_schema.is_some() {
            return None;
        }
        let new: Vec<(Lost, String)> = {
            let missing = lock(&self.missing).clone();
            let mut told = lock(&self.told);
            let new = missing.difference(&told).cloned().collect();
            told.extend(missing);
            new
        };
        let key = |(_, place): &(Lost, String)| format!("unread:{place}");
        let new: Vec<_> = (new.into_iter())
            .filter(|one| !self.done_once(&key(one)).unwrap_or(false))
            .collect();
        let noted: Result<()> = new.iter().try_for_each(|one| self.note_once(&key(one)));
        if let Err(e) = noted {
            tracing::warn!("note what the user was told of: {e:#}");
        }
        say(&new)
    }
}

fn say(missing: &[(Lost, String)]) -> Option<String> {
    let all: Vec<String> = [Lost::Thread, Lost::Project, Lost::Message, Lost::Comments]
        .into_iter()
        .map(|what| (what, missing.iter().filter(|(w, _)| *w == what).count()))
        .filter(|(_, n)| *n > 0)
        .map(|(what, n)| what.many(n))
        .collect();
    let (last, rest) = all.split_last()?;
    let list = match rest {
        [] => last.clone(),
        rest => format!("{} and {last}", rest.join(", ")),
    };
    Some(match missing.len() {
        1 => format!("Trek couldn't read {list}, so it isn't shown. It stays saved as it is."),
        _ => {
            format!("Trek couldn't read {list}, so they aren't shown. They stay saved as they are.")
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::{Item, SubLogChange, Unsent, WaitKind, WaitOutcome};
    use crate::types::{AgentId, Effort, HandHolding, TokenUsage, UsageCost};
    use rusqlite::params;
    use rusqlite::types::Value as Cell;
    use std::path::Path;
    use trek_test_fixtures::odd::{ANSWER, Odd};

    /// Every table with something of a thread's in it, and the column that says whose it is.
    const ROWS: &[(&str, &str)] = &[
        ("threads", "id"),
        ("threads", "id"),
        ("projects", "path"),
        ("items", "thread_id"),
        ("items", "thread_id"),
        ("checkpoints", "thread_id"),
        ("tool_lines", "thread_id"),
        ("reviews", "thread_id"),
        ("review_notes", "thread_id"),
        ("machine_starts", "thread_id"),
        ("carried", "thread_id"),
        ("wakes", "child_id"),
        ("unsent_messages", "key"),
        ("interrupted_turns", "thread_id"),
        ("awaited_threads", "thread_id"),
        ("awaited_replies", "thread_id"),
        ("pr_checks", "thread_id"),
        ("sub_logs", "thread_id"),
        ("sub_log_items", "thread_id"),
        ("token_usage", "thread_id"),
        ("turn_stops", "thread_id"),
        ("waits", "thread_id"),
    ];

    /// A thread in a folder of its own, with one of everything Trek keeps for a thread. Its id.
    fn fill(s: &Store, cwd: &Path) -> String {
        std::fs::create_dir_all(cwd).unwrap();
        let codex = AgentId::Codex;
        let (effort, level) = (Effort::High, HandHolding::Auto);
        let t = s
            .create_thread(Some(cwd), codex.clone(), None, effort, level)
            .unwrap();
        let id = t.id.as_str();
        let said = Item::User {
            text: "badger".into(),
            images: vec![],
            at: Some(5),
            resume: None,
            aside: false,
        };
        let call = Item::Tool {
            id: "c".into(),
            title: "Bash".into(),
            detail: "ls".into(),
            output: String::new(),
            status: crate::store::ToolStatus::Done,
        };
        let ids = [format!("{id}-1"), format!("{id}-2")];
        s.append_items(id, [(ids[0].as_str(), &said), (ids[1].as_str(), &call)])
            .unwrap();
        s.add_checkpoint(id, "c", cwd, "abc").unwrap();
        s.set_tool_lines(id, "c", Some((1, 2))).unwrap();
        s.set_review(id, Some("{}")).unwrap();
        s.set_review_notes(id, Some("{}")).unwrap();
        s.set_machine_start(id, Some("{}")).unwrap();
        s.set_carried(id, Some("{}")).unwrap();
        s.await_report("parent", id).unwrap();
        s.note_interrupted(id, false, None, 5).unwrap();
        s.await_thread(id).unwrap();
        s.await_reply(id, "peer").unwrap();
        s.set_pr_check(id, "https://github.com/a/b/pull/1", Some("{}"))
            .unwrap();
        let step = SubLogChange {
            prompt: Some("p"),
            items: &[(0, &said)],
            dropped: 0,
        };
        s.save_sub_log(id, "c", step).unwrap();
        let tokens = TokenUsage {
            input: 7,
            ..Default::default()
        };
        let cost = UsageCost {
            usd: 0.5,
            reported: true,
        };
        s.record_usage(id, 5, &codex, Some("m"), &tokens, Some(cost))
            .unwrap();
        s.record_stop_why(id, 5, 1, true, Some("crashed")).unwrap();
        s.record_wait(id, 5, 6, WaitKind::Question, WaitOutcome::Answered)
            .unwrap();
        t.id
    }

    fn unsent(id: &str) -> Unsent {
        Unsent {
            key: id.into(),
            text: "half a message".into(),
            images: vec![],
        }
    }

    /// The row numbered `row` of `table`, as it is on disk.
    fn raw(s: &Store, table: &str, row: i64) -> Vec<String> {
        s.with(|c| {
            // As its bytes: not all of it may be text where it says so.
            let columns: Vec<String> = c
                .prepare(&format!("SELECT name FROM pragma_table_info('{table}')"))?
                .query_map([], |r| r.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            let cells = columns.iter().map(|n| format!("typeof({n}) || hex({n})"));
            let cells = cells.collect::<Vec<_>>().join(", ");
            let sql = format!("SELECT {cells} FROM {table} WHERE rowid = ?1");
            c.query_row(&sql, [row], |r| {
                (0..columns.len()).map(|i| r.get(i)).collect()
            })
        })
        .unwrap_or_default()
    }

    /// Change one to three cells of one of `hurt`'s rows. Its table and number.
    fn damage(s: &Store, hurt: &str, folder: &Path, o: &mut Odd) -> (&'static str, i64) {
        let (table, key) = ROWS[o.below(ROWS.len())];
        let whose = match table {
            "projects" => folder.display().to_string(),
            _ => hurt.to_string(),
        };
        let row: i64 = s
            .with(|c| {
                let sql = format!("SELECT MIN(rowid) FROM {table} WHERE {key} = ?1");
                c.query_row(&sql, [whose], |r| r.get(0))
            })
            .unwrap();
        let columns: Vec<String> = s
            .with(|c| {
                c.prepare(&format!("SELECT name FROM pragma_table_info('{table}')"))?
                    .query_map([], |r| r.get(0))?
                    .collect()
            })
            .unwrap();
        for _ in 0..1 + o.below(3) {
            // Its number is where it is, not what's in it.
            let column = o.one(&columns.iter().map(String::as_str).collect::<Vec<_>>());
            if column == "pk" {
                continue;
            }
            let mut value = "?2";
            let cell = match o.below(8) {
                0 => Cell::Null,
                1 => Cell::Integer([0, -1, i64::MIN, i64::MAX][o.below(4)]),
                2 => Cell::Real([0.5, f64::INFINITY, -1e300][o.below(3)]),
                3 => Cell::Blob(vec![0xff, 0, 0xfe]),
                4 => Cell::Text(String::new()),
                // A message, cut off.
                5 => Cell::Text(r#"{"kind":"user","text":"badg"#.into()),
                // Text, as far as SQLite knows.
                6 => {
                    value = "CAST(?2 AS TEXT)";
                    Cell::Blob(vec![b'a', 0xff, 0xfe])
                }
                _ => Cell::Text(o.text(&[ANSWER], &["{", "}", "\"", "null"])),
            };
            // What the table itself refuses can't be in it. (Its triggers are Trek's: a damaged
            // disk doesn't run them.)
            let _ = s.with(|c| {
                c.execute_batch(
                    "PRAGMA recursive_triggers = OFF; DROP TRIGGER IF EXISTS items_search_update;",
                )?;
                c.execute(
                    &format!("UPDATE {table} SET {column} = {value} WHERE rowid = ?1"),
                    params![row, cell],
                )
            });
        }
        (table, row)
    }

    /// Whatever a damaged disk or another program left in one row, nothing panics, every list
    /// has the others, and what can't be read is still there after a launch and its housekeeping.
    #[test]
    fn a_damaged_row_leaves_the_others_and_stays() {
        let dir = std::env::temp_dir().join(format!("trek-rows-{}", uuid::Uuid::new_v4()));
        let mut lost = 0;
        for seed in 1..=600 {
            let mut o = Odd::new(seed);
            let s = Store::in_memory().unwrap();
            let folders = [dir.join("hurt"), dir.join("whole")];
            let (hurt, whole) = (fill(&s, &folders[0]), fill(&s, &folders[1]));
            s.save_unsent_messages(&[unsent(&hurt), unsent(&whole)])
                .unwrap();
            let (table, row) = damage(&s, &hurt, &folders[0], &mut o);
            let before = raw(&s, table, row);
            let at = |what: &str| format!("{what}, seed {seed}: {table}");
            let has = |what: &str, all: Vec<String>| {
                assert!(all.contains(&whole), "{}", at(what));
            };
            let ids = |all: Vec<crate::store::Thread>| all.into_iter().map(|t| t.id).collect();
            let firsts = |all: Vec<(String, String)>| all.into_iter().map(|r| r.0).collect();
            let one = std::slice::from_ref(&whole);

            // As a launch does, then what goes on behind it.
            let closed = s.close_interrupted_turns();
            assert!(closed.is_ok(), "{}", at("open turns"));
            assert!(s.drop_orphan_side_chats().is_ok(), "{}", at("side chats"));
            while s.backfill_search(10).expect("the index") {}
            assert!(s.prune_search().is_ok(), "{}", at("prune"));

            has("threads", ids(s.threads().unwrap()));
            has("since", ids(s.threads_since(0).unwrap()));
            assert!(s.archived_threads(10).is_ok(), "{}", at("archived"));
            let projects = s.projects().unwrap();
            let named = |p: &crate::store::Project| p.path.ends_with("whole");
            assert!(projects.iter().any(named), "{}", at("projects"));
            assert!(s.ensure_project(&folders[1]).is_ok(), "{}", at("a project"));
            has("reviews", firsts(s.reviews().unwrap()));
            has("notes", firsts(s.review_notes().unwrap()));
            has("starts", firsts(s.machine_starts().unwrap()));
            has("carried", firsts(s.carried().unwrap()));
            let held = s.held_reports().unwrap();
            has("reports", held.into_iter().map(|r| r.1).collect());
            let kept = s.unsent_messages().unwrap();
            has("unsent", kept.iter().map(|m| m.key.clone()).collect());
            let turns = s.interrupted_turns().unwrap();
            has("cut off", turns.into_iter().map(|t| t.thread).collect());
            let awaited = s.awaited_threads().unwrap();
            has("awaited", awaited.into_iter().map(|a| a.0).collect());
            has("replies", firsts(s.awaited_replies().unwrap()));
            let checks = s.pr_checks().unwrap();
            has("checks", checks.into_iter().map(|c| c.0).collect());
            let used = s.usage_between(0, 10).unwrap();
            has("usage", used.into_iter().map(|u| u.thread_id).collect());
            let failed = s.failed_turns(0, 10).unwrap();
            has("failed", failed.into_iter().map(|f| f.thread_id).collect());
            let events = s.tool_events(None, 0).unwrap();
            has("events", events.into_iter().map(|e| e.0).collect());
            let did = s.activity_between(0, 10).unwrap();
            has("activity", did.into_iter().map(|a| a.0).collect());
            has("waits", s.wait_counts().unwrap().into_keys().collect());
            has("counts", s.usage_counts().unwrap().into_keys().collect());
            has("stops", s.turns_stopped().unwrap().into_keys().collect());
            let sums = s.usage_since_by_agent(0).unwrap();
            assert!(sums.iter().any(|u| u.tokens.input >= 7), "{}", at("sums"));
            let found = s.search("badger", 10).unwrap();
            has("search", found.into_iter().map(|h| h.thread_id).collect());
            assert_eq!(s.items(&whole).unwrap().len(), 2);
            assert_eq!(s.checkpoints(&whole).unwrap().len(), 1);
            assert_eq!(s.usage_of(one).unwrap().len(), 1);
            assert_eq!(s.activity_of(one).unwrap().len(), 2);

            // And of its own, the rest.
            for id in [&hurt, &whole] {
                assert!(s.items(id).is_ok() && s.last_items(id, 9).is_ok());
                assert!(s.sub_logs(id).is_ok(), "{}", at("steps"));
                assert!(s.tool_lines(id).is_ok(), "{}", at("lines"));
                assert!(s.checkpoints(id).is_ok(), "{}", at("checkpoints"));
                assert!(s.descendants(id).is_ok() && s.sub_agents(id).is_ok());
            }
            assert!(s.levels_on_disk().is_ok(), "{}", at("levels"));

            s.save_unsent_messages(&kept).unwrap();
            let missing = lock(&s.missing).clone();
            if missing.is_empty() {
                assert_eq!(s.tell_unread(), None);
            } else {
                lost += 1;
                assert_eq!(raw(&s, table, row), before, "{}", at("changed"));
                assert!(s.tell_unread().is_some(), "{}", at("said"));
                assert_eq!(s.tell_unread(), None, "{}", at("said twice"));
                // Nor at the next launch.
                lock(&s.told).clear();
                assert_eq!(s.tell_unread(), None, "{}", at("said again"));
            }
            if table == "threads" {
                let left: i64 = s
                    .with(|c| c.query_row("SELECT COUNT(*) FROM items", [], |r| r.get(0)))
                    .unwrap();
                assert_eq!(left, 4, "{}", at("its messages"));
            }
            // Whatever is damaged, a thread can be deleted.
            for id in [&whole, &hurt] {
                assert!(s.delete_thread(id).is_ok(), "{}", at("delete"));
            }
        }
        assert!(lost > 40, "{lost}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn whats_missing_is_said_in_a_sentence() {
        let one = |what| (what, "x".to_string());
        assert_eq!(say(&[]), None);
        assert_eq!(
            say(&[one(Lost::Thread)]).unwrap(),
            "Trek couldn't read 1 saved thread, so it isn't shown. It stays saved as it is."
        );
        let all = [Lost::Message, Lost::Thread, Lost::Comments, Lost::Message];
        assert_eq!(
            say(&all.map(one)).unwrap(),
            "Trek couldn't read 1 saved thread, 2 saved messages and 1 saved set of review comments, so they aren't shown. They stay saved as they are."
        );
    }
}
