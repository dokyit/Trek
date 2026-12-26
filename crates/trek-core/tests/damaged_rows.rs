//! What one damaged row in the database may cost (that row, for now) and what a deleted thread may
//! leave behind (nothing). Through what the app calls, on a file another program has written in.

use rusqlite::{Connection, params};
use std::path::PathBuf;
use trek_core::orchestrate::Outcome;
use trek_core::store::{Item, Store, Thread, ToolStatus, Unsent};
use trek_core::types::{AgentId, Effort, HandHolding, ThreadSource, TokenUsage};

struct Disk(PathBuf);

impl Disk {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!("trek-damaged-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        Disk(dir)
    }

    fn store(&self) -> Store {
        Store::open(&self.0.join("trek.sqlite")).unwrap()
    }

    /// Change the file as a damaged disk would: past Trek and the index it keeps in step.
    fn damage(&self, sql: &str, of: &str) {
        let c = Connection::open(self.0.join("trek.sqlite")).unwrap();
        c.execute_batch("DROP TRIGGER IF EXISTS items_search_update")
            .unwrap();
        assert_eq!(c.execute(sql, [of]).unwrap(), 1);
    }

    fn count(&self, sql: &str) -> i64 {
        let c = Connection::open(self.0.join("trek.sqlite")).unwrap();
        c.query_row(sql, [], |r| r.get(0)).unwrap()
    }
}

impl Drop for Disk {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn user(text: &str, at: i64) -> Item {
    Item::User {
        text: text.into(),
        images: vec![],
        at: Some(at),
        resume: None,
        aside: false,
    }
}

fn thread(s: &Store, side_of: Option<&str>, text: &str) -> Thread {
    let (effort, level) = (Effort::High, HandHolding::Auto);
    let mut t = s
        .create_thread(None, AgentId::Codex, None, effort, level)
        .unwrap();
    t.title = format!("{text} title");
    t.side_of = side_of.map(str::to_string);
    s.save_thread(&t).unwrap();
    let call = Item::Tool {
        id: "c".into(),
        title: "Bash".into(),
        detail: format!("echo {text}"),
        output: String::new(),
        status: ToolStatus::Done,
    };
    let ids = [format!("{}-1", t.id), format!("{}-2", t.id)];
    let items = [(ids[0].as_str(), &user(text, 5)), (ids[1].as_str(), &call)];
    s.append_items(&t.id, items).unwrap();
    t
}

/// What a launch does with the store, and what goes on behind it.
fn launch(s: &Store) {
    s.close_interrupted_turns().unwrap();
    s.drop_orphan_side_chats().unwrap();
    while s.backfill_search(100).unwrap() {}
    s.prune_search().unwrap();
}

#[test]
fn one_damaged_thread_leaves_the_others_listed() {
    let disk = Disk::new();
    let s = disk.store();
    let (hurt, whole) = (thread(&s, None, "badger"), thread(&s, None, "otter"));
    disk.damage("UPDATE threads SET effort = x'ff' WHERE id = ?1", &hurt.id);
    launch(&s);
    let listed: Vec<String> = s.threads().unwrap().into_iter().map(|t| t.id).collect();
    assert_eq!(listed, [whole.id]);
    assert_eq!(disk.count("SELECT COUNT(*) FROM threads"), 2);
}

#[test]
fn a_thread_whose_id_is_damaged_keeps_its_conversation_and_side_chats() {
    // As something that isn't text, and as text that's another id.
    for id in ["x'ff00'", "'0199-another'"] {
        let disk = Disk::new();
        let s = disk.store();
        let hurt = thread(&s, None, "badger");
        thread(&s, Some(&hurt.id), "aside");
        let sql = format!("UPDATE threads SET id = {id} WHERE id = ?1");
        disk.damage(&sql, &hurt.id);
        launch(&s);
        launch(&disk.store());
        assert_eq!(disk.count("SELECT COUNT(*) FROM threads"), 2, "{id}");
        assert_eq!(disk.count("SELECT COUNT(*) FROM items"), 4, "{id}");
    }
}

/// Rules another computer's agent brought for a thread don't fall away with a damaged row.
#[test]
fn what_came_with_a_thread_from_another_computer_stays_known() {
    let disk = Disk::new();
    let s = disk.store();
    s.set_machine_start("a", Some("{}")).unwrap();
    s.set_machine_start("b", Some("{}")).unwrap();
    disk.damage(
        "UPDATE machine_starts SET data = x'ff' WHERE thread_id = ?1",
        "b",
    );
    let mut all = s.machine_starts().unwrap_or_default();
    all.sort();
    assert_eq!(
        all,
        [("a".into(), "{}".into()), ("b".into(), String::new())]
    );
    assert_eq!(s.machine_start("b").unwrap(), Some(String::new()));
}

/// A thread whose work is on another computer isn't opened here for want of a readable row.
#[test]
fn a_thread_another_computer_has_stays_known() {
    let disk = Disk::new();
    let s = disk.store();
    s.set_carried("a", Some("{}")).unwrap();
    disk.damage("UPDATE carried SET data = x'ff' WHERE thread_id = ?1", "a");
    assert_eq!(s.carried().unwrap(), [("a".into(), String::new())]);
    s.set_carried("a", None).unwrap();
    assert!(s.carried().unwrap().is_empty());
}

/// A schedule another computer has doesn't run here for want of a readable row.
#[test]
fn a_schedule_another_computer_has_stays_known() {
    let disk = Disk::new();
    let s = disk.store();
    s.set_schedule("sent:quill:1", Some("{}")).unwrap();
    disk.damage(
        "UPDATE schedules SET data = x'ff' WHERE key = ?1",
        "sent:quill:1",
    );
    assert_eq!(
        s.schedules().unwrap(),
        [("sent:quill:1".into(), String::new())]
    );
    s.set_schedule("sent:quill:1", None).unwrap();
    assert!(s.schedules().unwrap().is_empty());
}

fn unsent(key: &str, text: &str) -> Unsent {
    Unsent {
        key: key.into(),
        text: text.into(),
        images: vec![],
    }
}

/// Nor to the next message for the same thread, which is saved as ever.
#[test]
fn an_unsent_message_that_cant_be_read_isnt_lost_to_the_next_save() {
    for damage in [
        "images = x'ff'",
        "images = '[\"a.png'",
        "images = CAST(x'5bff5d' AS TEXT)",
        "text = CAST(x'6861ff' AS TEXT)",
    ] {
        let disk = Disk::new();
        let s = disk.store();
        let (a, b) = (unsent("thread:a", "half"), unsent("thread:b", "half"));
        s.save_unsent_messages([&a, &b]).unwrap();
        let sql = format!("UPDATE unsent_messages SET {damage} WHERE key = ?1");
        disk.damage(&sql, "thread:a");
        let as_it_is = "SELECT COUNT(*) FROM unsent_messages WHERE rowid = 1 AND hex(text) || hex(images) <> hex('half[]')";
        assert_eq!(s.unsent_messages().unwrap(), [b.clone()], "{damage}");
        s.save_unsent_messages([&b]).unwrap();
        assert_eq!(disk.count(as_it_is), 1, "{damage}");
        // And what's typed there next is saved, again and again.
        for text in ["new", "newer"] {
            let new = unsent("thread:a", text);
            s.save_unsent_messages([&new]).unwrap();
            assert_eq!(s.unsent_messages().unwrap(), [new], "{damage}");
            assert_eq!(disk.count(as_it_is), 1, "{damage}");
            assert_eq!(disk.count("SELECT COUNT(*) FROM unsent_messages"), 2);
        }
        // Until the thread is deleted: then it goes too, as what can be read does.
        let t = thread(&s, None, "badger");
        disk.damage(
            "UPDATE unsent_messages SET key = replace(key, 'thread:a', 'thread:' || ?1) WHERE rowid = 1",
            &t.id,
        );
        s.delete_thread(&t.id).unwrap();
        assert_eq!(disk.count(as_it_is), 0, "{damage}");
    }
}

/// A deleted thread takes what was kept by its own id, and nothing that only ends alike.
#[test]
fn a_deleted_thread_takes_no_unsent_message_but_its_own() {
    let disk = Disk::new();
    let s = disk.store();
    let t = thread(&s, None, "badger");
    let key = |before: &str| format!("{before}{}", t.id);
    let its = ["thread:", "switch:", "queue:", "waits:"].map(|k| unsent(&key(k), "x"));
    let others = ["draft:/a/", "ide|draft:/a/", "thread:x"].map(|k| unsent(&key(k), "x"));
    s.save_unsent_messages(its.iter().chain(&others)).unwrap();
    s.delete_thread(&t.id).unwrap();
    let mut left = s.unsent_messages().unwrap();
    left.sort_by_key(|m| others.iter().position(|o| o == m));
    assert_eq!(left, others);
}

/// A side chat or sub-agent whose id is damaged stays where it is, and holds up nothing else: its
/// thread is deleted, and a launch clears what other deleted threads left.
#[test]
fn a_damaged_id_in_the_family_doesnt_stop_a_deletion() {
    for id in ["NULL", "x'ff00'", "CAST(x'61ff' AS TEXT)"] {
        let disk = Disk::new();
        let s = disk.store();
        let (top, other) = (thread(&s, None, "badger"), thread(&s, None, "badger"));
        let (hurt, side) = (
            thread(&s, Some(&top.id), "aside"),
            thread(&s, Some(&top.id), "aside"),
        );
        let late = thread(&s, Some(&other.id), "aside");
        disk.damage(
            &format!("UPDATE threads SET id = {id} WHERE id = ?1"),
            &hurt.id,
        );
        s.delete_thread(&top.id).unwrap();
        for gone in [&top, &side] {
            assert!(s.thread(&gone.id).unwrap().is_none(), "{id}");
        }
        // Another thread's side chat, saved after that one was deleted.
        disk.damage("DELETE FROM threads WHERE id = ?1", &other.id);
        s.note_once(&format!("deleted:{}", other.id)).unwrap();
        let cleared = s.drop_orphan_side_chats().unwrap();
        let cleared: Vec<&str> = cleared.iter().map(|(t, _)| t.id.as_str()).collect();
        assert_eq!(cleared, [late.id.as_str()], "{id}");
        assert_eq!(disk.count("SELECT COUNT(*) FROM threads"), 1, "{id}");
    }
}

/// A folder is another thread's too while any row says so, one put away or that can't be read
/// included; where that can't be told, it's an error, not a no.
#[test]
fn a_folder_another_thread_works_in_is_known() {
    let disk = Disk::new();
    let s = disk.store();
    let folder = disk.0.join("chat");
    let within = |s: &Store, cwd: &std::path::Path| {
        let mut t = thread(s, None, "badger");
        t.cwd = Some(cwd.to_path_buf());
        s.save_thread(&t).unwrap();
        t
    };
    let alone = within(&s, &disk.0.join("chat two"));
    assert!(!s.works_in(&folder).unwrap());
    for damage in [
        "archived_at = 5",
        "effort = x'ff'",
        "id = x'ff'",
        "cwd = cwd || '/in it'",
    ] {
        let t = within(&s, &folder);
        disk.damage(&format!("UPDATE threads SET {damage} WHERE id = ?1"), &t.id);
        assert!(s.works_in(&folder).unwrap(), "{damage}");
        disk.damage(
            "DELETE FROM threads WHERE title = ?1 AND cwd NOT LIKE '%two'",
            &t.title,
        );
    }
    assert!(!s.works_in(&folder).unwrap());
    // One the user deleted that has to stay, for its session, works nowhere.
    let mut t = within(&s, &folder);
    t.source = ThreadSource::Codex;
    s.save_thread(&t).unwrap();
    s.remove_imported(&t.id).unwrap();
    assert!(!s.works_in(&folder).unwrap());
    for cwd in ["x'ff'", "CAST(x'61ff' AS TEXT)"] {
        disk.damage(
            &format!("UPDATE threads SET cwd = {cwd} WHERE id = ?1"),
            &alone.id,
        );
        assert!(s.works_in(&folder).is_err(), "{cwd}");
    }
}

/// A sub-agent that came back with something isn't one that was cut off, whatever became of its
/// report.
#[test]
fn a_damaged_report_isnt_one_that_never_came() {
    let disk = Disk::new();
    let s = disk.store();
    s.await_report("parent", "working").unwrap();
    for damage in ["'{\"id\":\"do'", "x'ff'", "CAST(x'ff' AS TEXT)"] {
        s.await_report("parent", "done").unwrap();
        disk.damage(
            &format!("UPDATE wakes SET report = {damage} WHERE child_id = ?1"),
            "done",
        );
        let held = s.held_reports().unwrap();
        assert_eq!(held[0], ("parent".into(), "working".into(), None));
        let (parent, child, report) = &held[1];
        assert_eq!((parent.as_str(), child.as_str()), ("parent", "done"));
        let Some(Outcome::Failed(why)) = report.as_ref().map(|r| &r.outcome) else {
            panic!("{damage}: {report:?}");
        };
        assert!(why.starts_with("It came back"), "{damage}: {why}");
    }
    assert_eq!(
        disk.count("SELECT COUNT(*) FROM wakes WHERE report IS NOT NULL"),
        1
    );
}

/// The user hears of each damaged row, those without an id of their own included, once each.
#[test]
fn every_row_that_cant_be_read_is_told_of() {
    let disk = Disk::new();
    let s = disk.store();
    let all = ["badger", "otter", "heron"].map(|text| thread(&s, None, text));
    for (t, id) in all.iter().zip(["x'ff'", "x'fe'", "NULL"]) {
        disk.damage(
            &format!("UPDATE threads SET id = {id} WHERE id = ?1"),
            &t.id,
        );
        s.threads().unwrap();
        let said = s.tell_unread().unwrap_or_default();
        assert!(said.contains("1 saved thread,"), "{id}: {said}");
        s.threads().unwrap();
        assert_eq!(s.tell_unread(), None);
    }
    let again = disk.store();
    again.threads().unwrap();
    assert_eq!(again.tell_unread(), None);
}

/// A message cut off in the middle costs no more than itself what's read out of all of them.
#[test]
fn one_cut_off_message_leaves_usage_activity_and_search() {
    let disk = Disk::new();
    let s = disk.store();
    let (hurt, whole) = (thread(&s, None, "badger"), thread(&s, None, "badger"));
    let first = format!("{}-1", hurt.id);
    disk.damage(
        r#"UPDATE items SET data = '{"kind":"user","text":"badg' WHERE id = ?1"#,
        &first,
    );
    // Everything is to be indexed again, as after an update that changes the index.
    // Titles that can't be read, and a row without an id, don't hold that up.
    let c = Connection::open(disk.0.join("trek.sqlite")).unwrap();
    c.execute_batch("DELETE FROM search_state WHERE key = 'version'")
        .unwrap();
    drop((c, s));
    for (what, set) in [
        ("lynx", "title = x'ff'"),
        ("mole", "title = CAST(x'61ff' AS TEXT)"),
        ("newt", "id = NULL"),
    ] {
        let t = thread(&disk.store(), None, what);
        let c = Connection::open(disk.0.join("trek.sqlite")).unwrap();
        c.execute_batch(
            "DROP TRIGGER threads_search_update; DELETE FROM search_state WHERE key = 'version'",
        )
        .unwrap();
        disk.damage(&format!("UPDATE threads SET {set} WHERE id = ?1"), &t.id);
    }
    let s = disk.store();
    let mut failed = vec![];
    for (what, has) in [
        (
            "the index",
            (0..100)
                .try_for_each(|_| s.backfill_search(100).map(drop))
                .is_ok(),
        ),
        (
            "search",
            s.search("badger", 5)
                .is_ok_and(|h| h.iter().any(|h| h.thread_id == whole.id)),
        ),
        (
            "activity",
            s.activity_between(0, 10)
                .is_ok_and(|a| a.iter().any(|a| a.0 == whole.id)),
        ),
        (
            "tools",
            s.tool_events(None, 0)
                .is_ok_and(|a| a.iter().any(|a| a.0 == whole.id)),
        ),
    ] {
        if !has {
            failed.push(what);
        }
    }
    assert!(failed.is_empty(), "{failed:?}");
}

/// What a person deletes is gone, all of it, and stays gone: what's saved for it late goes too.
#[test]
fn a_deleted_thread_leaves_nothing_of_itself() {
    let disk = Disk::new();
    let s = disk.store();
    let gone = thread(&s, None, "badger");
    let side = thread(&s, Some(&gone.id), "badger");
    let kept = thread(&s, None, "otter");
    for t in [&gone, &side, &kept] {
        let note = if t.id == kept.id { "otter" } else { "badger" };
        s.set_review_notes(&t.id, Some(note)).unwrap();
        s.set_review(&t.id, Some(note)).unwrap();
        s.note_interrupted(&t.id, true, Some(note), 5).unwrap();
        s.await_thread(&t.id).unwrap();
        s.set_pr_check(&t.id, "u", Some(note)).unwrap();
        s.add_checkpoint(&t.id, "i", &disk.0, note).unwrap();
        let tokens = TokenUsage {
            input: 7,
            ..Default::default()
        };
        s.record_usage(&t.id, 5, &AgentId::Codex, None, &tokens, None)
            .unwrap();
    }
    // One of them can't be read, and gave way to a new one.
    s.set_review_notes(&gone.id, Some("{badger")).unwrap();
    s.put_notes_aside(&gone.id).unwrap();
    s.set_review_notes(&gone.id, Some("badger")).unwrap();
    let unsent = |t: &Thread, text: &str| unsent(&format!("thread:{}", t.id), text);
    s.save_unsent_messages(&[unsent(&gone, "badger"), unsent(&kept, "otter")])
        .unwrap();
    s.delete_thread(&gone.id).unwrap();
    // A turn that was still at work saves once more.
    let late = user("badger again", 6);
    s.append_items(&gone.id, [("late", &late)]).unwrap();
    s.append_items(&side.id, [("late-too", &late)]).unwrap();
    launch(&s);

    assert!(s.search("badger", 5).unwrap().is_empty());
    let c = Connection::open(disk.0.join("trek.sqlite")).unwrap();
    let tables: Vec<String> = c
        .prepare("SELECT name FROM sqlite_master WHERE type = 'table'")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    let mut kept_rows = 0;
    for table in tables {
        let mut st = c.prepare(&format!("SELECT * FROM \"{table}\"")).unwrap();
        let n = st.column_count();
        let mut rows = st.query([]).unwrap();
        while let Some(r) = rows.next().unwrap() {
            for i in 0..n {
                let Ok(cell) = r.get::<_, String>(i) else {
                    continue;
                };
                assert!(!cell.contains("badger"), "{table}: {cell}");
                // Its id is noted, and what sessions it had, so that no import brings it back.
                if !["done_once", "retired_sessions"].contains(&table.as_str()) {
                    assert!(!cell.contains(&gone.id), "{table}: {cell}");
                    assert!(!cell.contains(&side.id), "{table}: {cell}");
                }
                kept_rows += cell.contains("otter") as usize;
            }
        }
    }
    assert!(kept_rows > 8, "the other's stay: {kept_rows}");
    let logs = std::fs::read_dir(disk.0.join("transcripts"));
    for log in logs.into_iter().flatten().flatten() {
        let name = log.file_name().to_string_lossy().into_owned();
        assert!(
            !name.contains(&gone.id) && !name.contains(&side.id),
            "{name}"
        );
    }
}

/// A deleted thread of another app's is known by its session alone, so that no import brings it
/// back: Trek's copy, its title and its search entries are gone.
#[test]
fn a_deleted_import_leaves_its_session_and_nothing_else() {
    let disk = Disk::new();
    let s = disk.store();
    let mut t = thread(&s, None, "badger");
    s.clear_items(&t.id).unwrap();
    t.source = ThreadSource::Codex;
    t.native_id = Some("session".into());
    t.imported_title = Some(t.title.clone());
    s.save_thread(&t).unwrap();
    let at = t.updated_at;
    s.index_imported(&t.id, Some(&[user("badger", 5)]), at)
        .unwrap();
    s.set_review_notes(&t.id, Some("badger")).unwrap();
    // Its side chats are Trek's own, and nothing else leads to them.
    let side = thread(&s, Some(&t.id), "badger");
    assert!(!s.search("badger", 5).unwrap().is_empty());
    s.remove_imported(&t.id).unwrap();
    launch(&s);
    assert!(s.search("badger", 5).unwrap().is_empty());
    assert!(s.was_deleted(&t.id) && s.was_deleted(&side.id));
    let c = Connection::open(disk.0.join("trek.sqlite")).unwrap();
    for sql in [
        "SELECT COUNT(*) FROM import_docs",
        "SELECT COUNT(*) FROM import_search",
        "SELECT COUNT(*) FROM title_search WHERE title LIKE '%badger%'",
        "SELECT COUNT(*) FROM review_notes",
        "SELECT COUNT(*) FROM threads WHERE title <> '' OR imported_title IS NOT NULL OR native_id <> 'session'",
    ] {
        let n: i64 = c.query_row(sql, [], |r| r.get(0)).unwrap();
        assert_eq!(n, 0, "{sql}");
    }
}

/// How long the store's part of a launch takes on a big database:
///
///   TREK_BIG=300000 cargo test -p trek-core --test damaged_rows -- --ignored --nocapture launch
#[test]
#[ignore = "a measurement"]
fn a_launch_on_a_big_database() {
    let messages: usize = std::env::var("TREK_BIG").map_or(300_000, |n| n.parse().unwrap());
    let disk = Disk::new();
    let s = disk.store();
    let threads: Vec<Thread> = (0..messages / 300)
        .map(|n| thread(&s, None, &format!("thread {n}")))
        .collect();
    let mut c = Connection::open(disk.0.join("trek.sqlite")).unwrap();
    let tx = c.transaction().unwrap();
    {
        let mut st = tx
            .prepare("INSERT INTO items (id, thread_id, seq, data, created_at) VALUES (?1, ?2, ?3, ?4, 5)")
            .unwrap();
        let filler = "words of an answer or of a tool ".repeat(20);
        for n in 0..messages {
            let of = &threads[n % threads.len()].id;
            let item = match n % 10 {
                0 => user(&format!("ask {n}"), n as i64),
                1 | 2 => Item::Assistant {
                    text: format!("{n} {filler}"),
                },
                _ => Item::Tool {
                    id: format!("c{n}"),
                    title: "Bash".into(),
                    detail: "ls".into(),
                    output: filler.clone(),
                    status: ToolStatus::Done,
                },
            };
            let data = serde_json::to_string(&item).unwrap();
            st.execute(params![format!("i{n}"), of, 10 + n as i64, data])
                .unwrap();
        }
    }
    tx.commit().unwrap();
    drop((c, s));
    let time = |what: &str, f: &mut dyn FnMut()| {
        let mut took: Vec<f64> = (0..5)
            .map(|_| {
                let t = std::time::Instant::now();
                f();
                t.elapsed().as_secs_f64() * 1000.
            })
            .collect();
        took.sort_by(f64::total_cmp);
        println!(
            "{what}: {:.1} ms (of five, {:.1} to {:.1})",
            took[2], took[0], took[4]
        );
    };
    println!("{messages} messages in {} threads", threads.len());
    time("open", &mut || drop(disk.store()));
    let s = disk.store();
    while s.backfill_search(1000).unwrap() {}
    time("turns left open", &mut || {
        drop(s.close_interrupted_turns().unwrap())
    });
    time("side chats", &mut || {
        drop(s.drop_orphan_side_chats().unwrap())
    });
    time("threads and projects", &mut || {
        drop((s.threads().unwrap(), s.projects().unwrap()))
    });
    time("one conversation", &mut || {
        drop(s.items_with_ids(&threads[3].id).unwrap())
    });
    time("behind it: clean-up", &mut || s.prune_search().unwrap());
    time("behind it: checkpoints", &mut || {
        drop(s.stale_checkpoints(0).unwrap())
    });
    time("Basecamp: activity", &mut || {
        drop(s.activity_between(0, i64::MAX).unwrap())
    });
    time("Basecamp: tools", &mut || {
        drop(s.tool_events(None, 0).unwrap())
    });
}
