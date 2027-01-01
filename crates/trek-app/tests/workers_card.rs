//! The card beside a sidebar row, mostly one with work out: when it opens and closes, where it sits,
//! and what its entries do by pointer and by keyboard. What it says is tested beside it
//! (`sidebar::workers_card`).

mod common;

use common::{Trek, open, run};
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{Bounds, ElementId, Pixels, TestAppContext, px};
use std::time::Duration;
use trek_app::workspace::Route;

/// A thread with `state`'s made-up work, in the sidebar and not open.
fn thread_with(trek: &Trek, cx: &mut TestAppContext, state: &str) -> String {
    let id = trek.quiet_thread(cx);
    trek.update(cx, |ws, cx| {
        assert!(ws.workers_demo(&id, state, cx));
        let project = Some(trek.project.clone());
        ws.navigate(Route::Draft { project }, cx);
    });
    trek.render(cx);
    id
}

/// Thread `id`'s row, wherever its state puts it.
fn row(trek: &Trek, cx: &mut TestAppContext, id: &str) -> String {
    ["live-line-", "inbox-", "line-"]
        .iter()
        .map(|p| format!("{p}{id}"))
        .find(|r| trek.visible(cx, r.clone()))
        .expect("a row")
}

fn hover(trek: &Trek, cx: &mut TestAppContext, id: impl Into<ElementId>) {
    let id = id.into();
    trek.window(cx, |window, cx| window.hover(id, cx));
    trek.render(cx);
}

fn wait(trek: &Trek, cx: &mut TestAppContext, ms: u64) {
    cx.executor().advance_clock(Duration::from_millis(ms));
    trek.render(cx);
}

fn card_of(trek: &Trek, cx: &TestAppContext) -> Option<String> {
    cx.read(|cx| {
        let sidebar = trek.root.read(cx).sidebar.read(cx);
        sidebar.card_open().map(str::to_string)
    })
}

#[test]
fn the_card_opens_once_the_pointer_rests_and_closes_after_it_leaves() {
    run(async |cx| {
        let trek = open(cx);
        let id = thread_with(&trek, cx, "three");
        let row = row(&trek, cx, &id);
        hover(&trek, cx, row);
        assert_eq!(card_of(&trek, cx), None, "passing over a row opens nothing");
        wait(&trek, cx, 600);
        assert_eq!(card_of(&trek, cx), Some(id.clone()));
        assert!(trek.visible(cx, "workers-card"));
        assert!(trek.visible(cx, ("workers-card-entry", 2usize)));
        assert!(trek.visible(cx, "workers-card-background"));

        // The pointer can go onto it: it stays, for as long as the pointer does.
        hover(&trek, cx, ("workers-card-entry", 0usize));
        wait(&trek, cx, 5_000);
        assert_eq!(card_of(&trek, cx), Some(id));

        hover(&trek, cx, "section-projects");
        wait(&trek, cx, 600);
        assert_eq!(card_of(&trek, cx), None);
        assert!(!trek.visible(cx, "workers-card"));
    });
}

#[test]
fn a_thread_with_a_sub_agent_that_asks_has_the_card_in_the_inbox() {
    run(async |cx| {
        let trek = open(cx);
        let id = thread_with(&trek, cx, "needs-you");
        let row = row(&trek, cx, &id);
        assert!(row.starts_with("inbox-"), "{row}");
        hover(&trek, cx, row);
        wait(&trek, cx, 600);
        let needs = trek.bounds(cx, "workers-card-needs").expect("who asks");
        let working = trek.bounds(cx, "workers-card-working").expect("who works");
        assert!(needs.top() < working.top());
    });
}

#[test]
fn an_entry_goes_to_its_sub_agent() {
    run(async |cx| {
        let trek = open(cx);
        let id = thread_with(&trek, cx, "three");
        let row = row(&trek, cx, &id);
        // The longest at work is the agent's own: its row is in the thread itself.
        hover(&trek, cx, row.clone());
        wait(&trek, cx, 600);
        trek.click(cx, ("workers-card-entry", 0usize));
        assert_eq!(card_of(&trek, cx), None);
        assert_eq!(
            trek.read(cx, |ws, _| ws.route.clone()),
            Route::Thread(id.clone())
        );

        // One Trek runs has a thread of its own.
        hover(&trek, cx, "section-projects");
        hover(&trek, cx, row);
        wait(&trek, cx, 600);
        trek.click(cx, ("workers-card-entry", 1usize));
        let title = trek.read(cx, |ws, _| match &ws.route {
            Route::Thread(id) => ws.thread(id).map(|t| t.title.clone()),
            _ => None,
        });
        assert_eq!(title.as_deref(), Some("Review the cache"));
    });
}

#[test]
fn the_keys_reach_it_move_in_it_and_come_back() {
    run(async |cx| {
        let trek = open(cx);
        let id = thread_with(&trek, cx, "three");
        let row = row(&trek, cx, &id);
        // Tab to the row, as the keyboard gets there.
        for _ in 0..80 {
            trek.press(cx, "tab");
            trek.press(cx, "right");
            trek.render(cx);
            if card_of(&trek, cx).is_some() {
                break;
            }
        }
        assert_eq!(card_of(&trek, cx), Some(id.clone()), "from {row}");
        // It stays without the pointer.
        wait(&trek, cx, 2_000);
        assert!(trek.visible(cx, "workers-card"));

        trek.press(cx, "escape");
        trek.render(cx);
        assert_eq!(card_of(&trek, cx), None);
        // Back on the row, so the same key opens it again.
        trek.press(cx, "right");
        trek.render(cx);
        assert_eq!(card_of(&trek, cx), Some(id));

        trek.press(cx, "down");
        trek.press(cx, "enter");
        let title = trek.read(cx, |ws, _| match &ws.route {
            Route::Thread(id) => ws.thread(id).map(|t| t.title.clone()),
            _ => None,
        });
        assert_eq!(title.as_deref(), Some("Review the cache"));
    });
}

#[test]
fn it_stays_in_the_window_beside_a_row_near_the_bottom() {
    run(async |cx| {
        let trek = open(cx);
        // The lowest of a list of rows, whichever order the sidebar puts them in.
        let ids: Vec<String> = (0..12).map(|_| thread_with(&trek, cx, "busy")).collect();
        let mut lowest: Option<(String, Bounds<Pixels>)> = None;
        for id in &ids {
            let row = row(&trek, cx, id);
            let at = trek.bounds(cx, row.clone()).expect("the row");
            if lowest.as_ref().is_none_or(|(_, low)| at.top() > low.top()) {
                lowest = Some((row, at));
            }
        }
        let (row, at) = lowest.expect("a row");
        hover(&trek, cx, row);
        wait(&trek, cx, 600);
        let card = trek.bounds(cx, "workers-card").expect("the card");
        let window = trek.window(cx, |window, _| window.viewport_size());
        assert!(
            at.top() + card.size.height > window.height,
            "low enough that the card has to move up: {at:?} {card:?}"
        );
        assert!(card.top() >= px(0.) && card.bottom() <= window.height);
        assert!(card.left() >= at.right(), "beside the row, not over it");
    });
}

#[test]
fn its_sub_agents_go_when_the_work_is_over_and_it_stays() {
    run(async |cx| {
        let trek = open(cx);
        let id = thread_with(&trek, cx, "one");
        let row = row(&trek, cx, &id);
        hover(&trek, cx, row);
        wait(&trek, cx, 600);
        assert!(trek.visible(cx, "workers-card"));
        trek.update(cx, |ws, cx| assert!(ws.workers_demo(&id, "clear", cx)));
        trek.render(cx);
        trek.render(cx);
        assert!(!trek.visible(cx, ("workers-card-entry", 0usize)));
        assert!(trek.visible(cx, "card-title"));
        assert_eq!(card_of(&trek, cx), Some(id));
    });
}

/// What a row's mark says, its card has in words: a turn a quit cut off, and news nobody has read
/// that isn't in the Inbox (snoozed here).
#[test]
fn the_card_says_what_a_cut_off_or_unread_threads_mark_means() {
    use trek_app::workspace::resume::{Offer, ResumeState};
    run(async |cx| {
        let trek = open(cx);
        let id = trek.quiet_thread(cx);
        let says = |cx: &mut TestAppContext| {
            trek.render(cx);
            let t = trek.read(cx, |ws, _| ws.thread(&id).unwrap().clone());
            cx.read(|cx| trek.root.read(cx).sidebar.read(cx).card_says(&t, cx))
        };
        for (state, waiting, words) in [
            (ResumeState::Offered, false, "Interrupted"),
            (ResumeState::Offered, true, "Waiting for you"),
            (ResumeState::Resuming, false, "Resuming…"),
            (ResumeState::Failed("gone".into()), false, "Couldn't resume"),
        ] {
            trek.update(cx, |ws, cx| {
                let turn = trek_core::interrupted::Interrupted {
                    thread: id.clone(),
                    waiting,
                    asked: None,
                    at: trek_core::store::now_ms(),
                    tries: 0,
                };
                ws.interrupted.insert(id.clone(), Offer { turn, state });
                cx.notify();
            });
            let said = says(cx);
            assert!(said.contains(words), "{said:?} has no {words:?}");
        }
        trek.update(cx, |ws, cx| {
            ws.interrupted.clear();
            ws.reload(cx);
        });
        assert!(!says(cx).contains("Unread"));
        trek.update(cx, |ws, cx| {
            ws.store
                .update_thread(&id, |t| {
                    t.snoozed_until = Some(trek_core::store::now_ms() + 3_600_000);
                    t.last_seen_at = 0;
                })
                .unwrap();
            ws.reload(cx);
        });
        let said = says(cx);
        assert!(said.contains("Unread"), "{said:?}");
    });
}

#[test]
fn the_keys_stay_with_their_sub_agent_and_go_back_to_the_row() {
    run(async |cx| {
        let trek = open(cx);
        let id = thread_with(&trek, cx, "three");
        for _ in 0..80 {
            trek.press(cx, "tab");
            trek.press(cx, "right");
            trek.render(cx);
            if card_of(&trek, cx).is_some() {
                break;
            }
        }
        // On the second, "Review the cache"; the first is done.
        trek.press(cx, "down");
        trek.render(cx);
        trek.update(cx, |ws, cx| {
            let live = ws.live.get_mut(&id).expect("live");
            for task in &mut live.tasks {
                task.done = Some(true);
            }
            live.revision += 1;
            cx.notify();
        });
        trek.render(cx);
        assert!(!trek.visible(cx, ("workers-card-entry", 2usize)));
        trek.press(cx, "enter");
        let title = trek.read(cx, |ws, _| match &ws.route {
            Route::Thread(id) => ws.thread(id).map(|t| t.title.clone()),
            _ => None,
        });
        assert_eq!(title.as_deref(), Some("Review the cache"));
    });
}
