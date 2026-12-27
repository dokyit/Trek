//! Long transcripts nobody reads give their memory back, and come back whole
//! (`workspace::idle_transcripts`).

mod common;

use common::{Trek, mock, open, run, store_items, transcript};
use gpui_kit::{ListOffset, TestAppContext};
use std::time::Duration;
use trek_app::workspace::idle_transcripts::{AWAY, KEPT_ROWS, SHORT};
use trek_app::workspace::{READ_AGAIN, Route};
use trek_core::store::{Item, Store, ToolStatus};
use trek_core::{Effort, HandHolding, RunState};

/// Rows of the long threads here: three of them are more than those at rest may hold.
const LONG: usize = 8_000;

/// A thread of `rows` rows, stored and not opened.
fn thread_of(trek: &Trek, cx: &mut TestAppContext, rows: usize) -> String {
    let mut items = transcript(rows.div_ceil(5));
    items.truncate(rows);
    thread_with(trek, cx, items)
}

fn thread_with(trek: &Trek, cx: &mut TestAppContext, items: Vec<Item>) -> String {
    trek.update(cx, |ws, cx| {
        let t = ws
            .store
            .create_thread(
                Some(&trek.project),
                mock(),
                None,
                Effort::Medium,
                HandHolding::Auto,
            )
            .expect("thread");
        store_items(&ws.store, &t.id, items);
        ws.reload(cx);
        t.id
    })
}

fn show(trek: &Trek, cx: &mut TestAppContext, id: &str) {
    trek.update(cx, |ws, cx| ws.navigate(Route::Thread(id.into()), cx));
    trek.render(cx);
}

/// `time` passes, and Trek looks for what can go, as it does every few seconds.
fn pass(trek: &Trek, cx: &mut TestAppContext, time: Duration) {
    let look = |ws: &mut trek_app::workspace::Workspace, cx: &mut gpui_kit::Context<_>| {
        ws.let_idle_transcripts_go(cx.background_executor().now(), cx)
    };
    trek.update(cx, look);
    cx.executor().advance_clock(time);
    trek.update(cx, look);
}

/// The thread's transcript is in memory; when it isn't, nothing of it is.
fn held(trek: &Trek, cx: &TestAppContext, id: &str) -> bool {
    trek.read(cx, |ws, _| {
        let live = &ws.live[id];
        assert!(live.loaded || live.items.is_empty(), "let go in part");
        live.loaded
    })
}

type Rows = Vec<(String, Item)>;

fn rows_of(trek: &Trek, cx: &TestAppContext, id: &str) -> Rows {
    trek.read(cx, |ws, _| {
        let items = &ws.live[id].items;
        (items.ids().iter().cloned())
            .zip(items.iter().cloned())
            .collect()
    })
}

fn place(trek: &Trek, cx: &TestAppContext) -> ListOffset {
    trek.thread_view(cx)
        .read_with(cx, |v, cx| v.list(cx).logical_scroll_top())
}

/// Three long threads opened one after another, `a` left at a place in its middle; then a short
/// one, which stays on screen.
fn three_long(trek: &Trek, cx: &mut TestAppContext) -> [String; 3] {
    let ids = [(); 3].map(|()| thread_of(trek, cx, LONG));
    let short = thread_of(trek, cx, 50);
    for (n, id) in ids.iter().enumerate() {
        show(trek, cx, id);
        if n == 0 {
            trek.thread_view(cx)
                .update(cx, |v, cx| v.scroll_to_row(1_000, cx));
            trek.render(cx);
        }
        // Left one after another: `a` longest ago.
        pass(trek, cx, Duration::from_secs(5));
    }
    show(trek, cx, &short);
    ids
}

#[test]
fn a_long_transcript_left_alone_goes_and_comes_back_whole_where_it_was() {
    run(async |cx| {
        let trek = open(cx);
        let ids = [(); 3].map(|()| thread_of(&trek, cx, LONG));
        let [a, b, c] = &ids;
        show(&trek, cx, a);
        trek.thread_view(cx)
            .update(cx, |v, cx| v.scroll_to_row(1_000, cx));
        trek.render(cx);
        let (rows, at) = (rows_of(&trek, cx, a), place(&trek, cx));
        assert_eq!(rows.len(), LONG);
        assert_eq!(at.item_ix, 1_000);
        for id in [b, c] {
            show(&trek, cx, id);
            pass(&trek, cx, Duration::from_secs(5));
        }
        let short = thread_of(&trek, cx, 50);
        show(&trek, cx, &short);

        // Gone from for less than `AWAY`, all three are as they were.
        pass(&trek, cx, AWAY - Duration::from_secs(20));
        assert!(ids.iter().all(|id| held(&trek, cx, id)));
        // Then the one left longest ago goes, and the rest are few enough to stay.
        pass(&trek, cx, Duration::from_secs(20));
        assert!(!held(&trek, cx, a));
        assert!(held(&trek, cx, b) && held(&trek, cx, c));
        const { assert!(2 * LONG <= KEPT_ROWS && 3 * LONG > KEPT_ROWS) };

        // Opened again: every row, under the ids it had, at the place it was left.
        show(&trek, cx, a);
        assert!(held(&trek, cx, a));
        assert!(rows_of(&trek, cx, a) == rows, "the rows came back changed");
        let back = place(&trek, cx);
        assert_eq!(
            (back.item_ix, back.offset_in_item),
            (at.item_ix, at.offset_in_item)
        );
    });
}

#[test]
fn what_anything_needs_stays() {
    run(async |cx| {
        let trek = open(cx);
        let [a, b, c] = three_long(&trek, cx);
        // `a` failed and hasn't been looked at since; a message waits for `b`; `c` is on screen.
        trek.update(cx, |ws, cx| {
            ws.store
                .update_thread(&a, |t| t.run_state = RunState::Failed)
                .unwrap();
            ws.reload(cx);
            ws.live
                .get_mut(&b)
                .unwrap()
                .queued
                .push(trek_core::queue::Queued::new("and the docs", vec![]));
        });
        show(&trek, cx, &c);
        pass(&trek, cx, 3 * AWAY);
        assert!([&a, &b, &c].into_iter().all(|id| held(&trek, cx, id)));
        // Once nothing does, it goes.
        trek.update(cx, |ws, cx| {
            ws.store
                .update_thread(&a, |t| t.run_state = RunState::Idle)
                .unwrap();
            ws.reload(cx);
            ws.live.get_mut(&b).unwrap().queued.clear();
        });
        let short = thread_of(&trek, cx, SHORT - 1);
        show(&trek, cx, &short);
        pass(&trek, cx, AWAY);
        assert!(!held(&trek, cx, &a));
    });
}

#[test]
fn nothing_said_in_a_thread_is_lost_as_it_goes_or_while_its_gone() {
    run(async |cx| {
        let trek = open(cx);
        let [a, b, _] = three_long(&trek, cx);
        let say = |trek: &Trek, cx: &mut TestAppContext, id: &str, text: &str| {
            trek.update(cx, |ws, _| {
                ws.live
                    .get_mut(id)
                    .unwrap()
                    .items
                    .push(Item::Notice { text: text.into() });
            })
        };
        // What was said comes after the history, once, in the thread and in the store.
        let kept = |trek: &Trek, cx: &mut TestAppContext, id: &str, said: &[&str]| {
            let shown = rows_of(trek, cx, id).into_iter().map(|(_, item)| item);
            let said: Vec<Item> = (said.iter())
                .map(|text| Item::Notice {
                    text: (*text).into(),
                })
                .collect();
            assert_eq!(shown.skip(LONG).collect::<Vec<_>>(), said);
            let stored = trek.read(cx, |ws, _| ws.store.items(id).unwrap());
            assert_eq!(stored.len(), LONG + said.len());
            assert_eq!(stored[LONG..], said);
        };
        // Said between turns and not saved yet: it's saved before the transcript goes.
        say(&trek, cx, &a, "before");
        pass(&trek, cx, AWAY);
        assert!(!held(&trek, cx, &a));
        // Said while it's gone, and saved: the history is read back, and it goes after that.
        say(&trek, cx, &a, "while gone");
        trek.update(cx, |ws, cx| ws.persist_now(&a, cx));
        assert!(held(&trek, cx, &a));
        kept(&trek, cx, &a, &["before", "while gone"]);
        // Said while it's gone, then opened.
        pass(&trek, cx, AWAY);
        assert!(!held(&trek, cx, &b));
        say(&trek, cx, &b, "while gone");
        show(&trek, cx, &b);
        kept(&trek, cx, &b, &["while gone"]);
        // So is its log, for agents to search: nothing in it was taken back.
        let (log, _) = trek.update(cx, |ws, _| {
            let all = &ws.live[&a].items;
            ws.store.sync_log(&a, Some(all), true).unwrap().unwrap()
        });
        let log = std::fs::read_to_string(log).unwrap();
        assert!(!log.contains("were taken back"));
        assert_eq!(log.matches("Step 7: tighten").count(), 1);
    });
}

/// Trek on a database file, and that file, where reads of transcripts can be made to fail.
fn on_disk(cx: &mut TestAppContext) -> (Trek, rusqlite::Connection) {
    let project = common::new_project("project");
    let db = common::new_project("unread").join("trek.sqlite");
    let mut settings = common::settings();
    settings.user_projects.push(project.display().to_string());
    let store = Store::open(&db).expect("store");
    store.ensure_project(&project).expect("project");
    let (ws, root, window) = common::launch(cx, store, settings);
    let trek = Trek {
        ws,
        root,
        window,
        project,
    };
    trek.render(cx);
    (trek, rusqlite::Connection::open(&db).expect("its file"))
}

/// No transcript can be read until `mend`.
fn fail_reads(disk: &rusqlite::Connection) {
    disk.execute_batch("ALTER TABLE items RENAME TO items_away")
        .unwrap();
}

fn mend(disk: &rusqlite::Connection) {
    disk.execute_batch("ALTER TABLE items_away RENAME TO items")
        .unwrap();
}

/// A notice in `id`, saved as its timer would.
fn say(trek: &Trek, cx: &mut TestAppContext, id: &str, text: &str) {
    trek.update(cx, |ws, cx| {
        let live = ws.live.get_mut(id).unwrap();
        live.items.push(Item::Notice { text: text.into() });
        ws.persist_now(id, cx);
    });
}

/// What `id` has after its `LONG` rows of history, in `items`.
fn said(items: Vec<Item>) -> Vec<String> {
    let after = items.into_iter().skip(LONG);
    after
        .map(|i| match i {
            Item::Notice { text } => text.to_string(),
            other => panic!("not said here: {other:?}"),
        })
        .collect()
}

/// `id` has `texts` after its history, once each, in the thread and in the store.
fn has_said(trek: &Trek, cx: &TestAppContext, id: &str, texts: &[&str]) {
    let shown = rows_of(trek, cx, id).into_iter().map(|(_, i)| i).collect();
    assert_eq!(said(shown), texts);
    let stored = trek.read(cx, |ws, _| ws.store.items(id).unwrap());
    assert_eq!(said(stored), texts);
}

/// Waiting for its history, with nothing of it taken for read.
fn waits(trek: &Trek, cx: &TestAppContext, id: &str) -> bool {
    trek.read(cx, |ws, _| !ws.live[id].loaded && ws.live[id].loading)
}

#[test]
fn a_history_that_cant_be_read_is_read_again_and_nothing_said_meanwhile_is_lost() {
    run(async |cx| {
        let (trek, disk) = on_disk(cx);
        let [a, b, _] = three_long(&trek, cx);
        pass(&trek, cx, AWAY);
        assert!(!held(&trek, cx, &a));
        // The read fails as something is said, and once more when it's tried again.
        fail_reads(&disk);
        say(&trek, cx, &a, "first");
        assert!(waits(&trek, cx, &a));
        say(&trek, cx, &a, "second");
        cx.executor().advance_clock(READ_AGAIN);
        cx.run_until_parked();
        assert!(waits(&trek, cx, &a));
        mend(&disk);
        cx.executor().advance_clock(2 * READ_AGAIN);
        cx.run_until_parked();
        assert!(held(&trek, cx, &a));
        has_said(&trek, cx, &a, &["first", "second"]);
        // From here on it's saved as ever.
        say(&trek, cx, &a, "third");
        has_said(&trek, cx, &a, &["first", "second", "third"]);

        // One that's opened as the read fails isn't an empty thread.
        pass(&trek, cx, AWAY);
        assert!(!held(&trek, cx, &b));
        fail_reads(&disk);
        show(&trek, cx, &b);
        assert!(waits(&trek, cx, &b));
        mend(&disk);
        cx.executor().advance_clock(READ_AGAIN);
        trek.render(cx);
        assert!(held(&trek, cx, &b));
        has_said(&trek, cx, &b, &[]);
    });
}

#[test]
fn what_was_said_is_kept_when_trek_quits_before_the_history_is_read_again() {
    run(async |cx| {
        let (trek, disk) = on_disk(cx);
        let [a, ..] = three_long(&trek, cx);
        // Its log has the history.
        let (log, _) = trek.update(cx, |ws, _| {
            let all = &ws.live[&a].items;
            ws.store.sync_log(&a, Some(all), true).unwrap().unwrap()
        });
        pass(&trek, cx, AWAY);
        assert!(!held(&trek, cx, &a));
        fail_reads(&disk);
        say(&trek, cx, &a, "kept at quit");
        assert!(waits(&trek, cx, &a));
        mend(&disk);
        let store = trek.read(cx, |ws, _| ws.store.clone());
        cx.quit();
        assert_eq!(said(store.items(&a).unwrap()), ["kept at quit"]);
        // The rest of the thread wasn't in memory: that doesn't mean it was taken back.
        store.sync_log(&a, None, true).unwrap();
        let log = std::fs::read_to_string(log).unwrap();
        assert!(!log.contains("were taken back"));
        assert_eq!(log.matches("Step 7: tighten").count(), 1);
        assert_eq!(log.matches("kept at quit").count(), 1);
    });
}

#[test]
fn both_panes_of_a_split_come_back() {
    run(async |cx| {
        let trek = open(cx);
        let ids = [(); 3].map(|()| thread_of(&trek, cx, LONG));
        let [a, b, c] = &ids;
        show(&trek, cx, c);
        show(&trek, cx, a);
        trek.update(cx, |ws, cx| ws.open_beside(b, cx));
        trek.render(cx);
        assert!(trek.read(cx, |ws, _| ws.on_screen(a) && ws.on_screen(b)));
        // Something else in their place for a good while: going back shows both at once.
        trek.update(cx, |ws, cx| ws.navigate(Route::Notes, cx));
        pass(&trek, cx, 3 * AWAY);
        assert!(held(&trek, cx, a) && held(&trek, cx, b));
    });
}

#[test]
fn a_history_only_read_here_is_neither_stored_nor_dropped() {
    run(async |cx| {
        let trek = open(cx);
        let [a, ..] = three_long(&trek, cx);
        // As another agent's history is while it's only read: none of it in the store.
        let items = trek.read(cx, |ws, _| ws.live[&a].items.to_vec());
        trek.update(cx, |ws, _| {
            ws.live.get_mut(&a).unwrap().items = trek_core::transcript::Transcript::unsaved(items);
        });
        pass(&trek, cx, 3 * AWAY);
        assert!(held(&trek, cx, &a));
        let stored = trek.read(cx, |ws, _| ws.store.items(&a).unwrap().len());
        assert_eq!(stored, LONG, "nothing was written for it");
    });
}

#[test]
fn how_its_sub_agents_ended_is_still_known() {
    run(async |cx| {
        let trek = open(cx);
        let [a, ..] = three_long(&trek, cx);
        let child = thread_of(&trek, cx, 5);
        trek.update(cx, |ws, cx| {
            let row = Item::Tool {
                id: trek_core::orchestrate::task_row(&child),
                title: "Sub-agent".into(),
                detail: "Look into it".into(),
                output: String::new(),
                status: ToolStatus::Denied,
            };
            ws.live.get_mut(&a).unwrap().items.push(row);
            ws.store
                .update_thread(&child, |t| t.parent_id = Some(a.clone()))
                .unwrap();
            ws.reload(cx);
        });
        let state = trek.read(cx, |ws, _| ws.task_state(&child));
        assert_eq!(state.label(), "Stopped");
        pass(&trek, cx, AWAY);
        assert!(!held(&trek, cx, &a));
        assert_eq!(trek.read(cx, |ws, _| ws.task_state(&child)), state);
        // And what was last said and done in it.
        let known = trek.read(cx, |ws, _| ws.sub_agents_ended(&a));
        show(&trek, cx, &a);
        assert_eq!(trek.read(cx, |ws, _| ws.sub_agents_ended(&a)), known);
    });
}
