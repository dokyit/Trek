//! Turns that fail for a reason that passes are taken up again by Trek itself: the network
//! (the thread waits offline and goes on once the connection is back), a crashed agent
//! (restarted once on its session) and the output limit (told to continue, once). A turn only
//! counts as failed once recovery gives up. The mock plays each: `mock:offline` fails every
//! turn of its session until `reconnect`, `mock:crash` and `mock:overflow` fail once.

mod common;

use common::{Trek, open, run};
use gpui_kit::TestAppContext;
use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;
use trek_app::workspace::attention::Why;
use trek_app::workspace::{Clock, Route};
use trek_core::RunState;
use trek_core::limit::{CONTINUE, Pause};
use trek_core::store::{Activity, Item, now_ms};

/// Run Trek's clock on the test clock: wall time moves as the executor's does.
fn test_clock(trek: &Trek, cx: &mut TestAppContext) {
    let exec = cx.executor();
    let (start, base) = (exec.now(), now_ms());
    trek.update(cx, move |ws, _| {
        ws.clock = Clock::new(move || base + (exec.now() - start).as_millis() as i64)
    });
}

/// Move the clock on by `secs`, a few seconds at a time, letting timers fire on the way.
fn skip(cx: &mut TestAppContext, secs: u64) {
    for _ in 0..secs.div_ceil(5) {
        cx.executor().advance_clock(Duration::from_secs(5));
        cx.run_until_parked();
    }
}

/// The connection as the test has it: Trek's looks at it say what the flag says.
fn connection(trek: &Trek, cx: &mut TestAppContext, up: bool) -> Rc<Cell<bool>> {
    let flag = Rc::new(Cell::new(up));
    let looks = flag.clone();
    trek.update(cx, move |ws, _| {
        ws.online_probe = Some(Rc::new(move |_| {
            let (tx, rx) = async_channel::bounded(1);
            let _ = tx.try_send(looks.get());
            rx
        }))
    });
    flag
}

fn pause(trek: &Trek, cx: &TestAppContext, id: &str) -> Option<Pause> {
    trek.read(cx, |ws, _| ws.pause(id).cloned())
}

fn said(trek: &Trek, cx: &TestAppContext, id: &str) -> Vec<String> {
    trek.items(cx, id)
        .into_iter()
        .filter_map(|i| match i {
            Item::User { text, .. } => Some(text),
            _ => None,
        })
        .collect()
}

fn session(trek: &Trek, cx: &TestAppContext, id: &str) -> String {
    trek.read(cx, |ws, _| ws.thread(id).and_then(|t| t.native_id.clone()))
        .expect("a session")
}

/// The thread's stopped turns as the store has them: (failed, reason).
fn stops(trek: &Trek, cx: &TestAppContext, id: &str) -> Vec<bool> {
    trek.read(cx, |ws, _| ws.store.activity_between(0, i64::MAX))
        .unwrap()
        .into_iter()
        .filter(|(t, _)| t == id)
        .filter_map(|(_, a)| match a {
            Activity::TurnStopped { failed, .. } => Some(failed),
            _ => None,
        })
        .collect()
}

/// Move the clock on five seconds at a time until `until` holds, letting each turn that went
/// out (in real time, on the mock's threads) end before the clock moves again.
async fn skip_until(
    trek: &Trek,
    cx: &mut TestAppContext,
    id: &str,
    what: &str,
    until: impl Fn(&trek_app::workspace::Workspace) -> bool,
) {
    for _ in 0..1_000 {
        if trek.read(cx, |ws, _| until(ws)) {
            return;
        }
        let thread = id.to_string();
        trek.wait(cx, "the turn in flight to end", |ws| {
            !ws.turn_running(&thread)
        })
        .await;
        skip(cx, 5);
    }
    panic!("never came: {what}");
}

async fn wait_offline(trek: &Trek, cx: &mut TestAppContext, id: &str) {
    let thread = id.to_string();
    trek.wait(cx, "the thread to wait offline", |ws| {
        ws.pause(&thread).is_some_and(|p| p.offline) && !ws.turn_running(&thread)
    })
    .await;
}

#[test]
fn a_turn_the_network_failed_goes_on_once_the_connection_is_back() {
    run(async |cx| {
        let trek = open(cx);
        test_clock(&trek, cx);
        let up = connection(&trek, cx, false);
        let id = trek.send(cx, "mock:offline fix the parser");
        wait_offline(&trek, cx, &id).await;
        // Waiting, not failed: no error, a note of what Trek does, and a bar that says it.
        assert_eq!(trek.run_state(cx, &id), RunState::Idle);
        let items = trek.items(cx, &id);
        assert!(
            !items.iter().any(|i| matches!(i, Item::Error { .. })),
            "{items:?}"
        );
        assert!(
            items.iter().any(|i| matches!(i, Item::Notice { text }
                if text.contains("ENOTFOUND") && text.ends_with("Trek carries on when the connection is back."))),
            "{items:?}"
        );
        let p = pause(&trek, cx, &id).unwrap();
        assert!(p.offline && p.resume && p.tries == 0, "{p:?}");
        trek.render(cx);
        assert!(trek.visible(cx, "offline-retry") && trek.visible(cx, "offline-cancel"));
        assert!(!trek.visible(cx, "limit-switch"));
        assert_eq!(stops(&trek, cx, &id), [false]);

        // Still down: Trek keeps looking, and sends nothing.
        skip(cx, 90);
        assert_eq!(said(&trek, cx, &id), ["mock:offline fix the parser"]);
        assert!(pause(&trek, cx, &id).is_some_and(|p| p.offline && p.tries == 0));

        // Back: "continue" goes by itself, and the turn finishes.
        trek_agents::mock::reconnect(&session(&trek, cx, &id));
        up.set(true);
        let thread = id.clone();
        skip_until(&trek, cx, &id, "the turn to go again and finish", |ws| {
            ws.pause(&thread).is_none()
                && !ws.turn_running(&thread)
                && ws
                    .live
                    .get(&thread)
                    .is_some_and(|l| matches!(l.items.last(), Some(Item::TurnEnd { .. })))
        })
        .await;
        assert_eq!(trek.run_state(cx, &id), RunState::Idle);
        assert_eq!(
            said(&trek, cx, &id).last().map(String::as_str),
            Some(CONTINUE)
        );
        assert!(pause(&trek, cx, &id).is_none());
        // Recovered: the turn the network stopped is no failure.
        assert_eq!(stops(&trek, cx, &id), [false]);
        assert!(
            trek.read(cx, |ws, _| ws.store.failed_turns(0, i64::MAX))
                .unwrap()
                .is_empty()
        );
    });
}

#[test]
fn a_thread_waiting_for_the_connection_says_offline_in_the_sidebar_and_the_inbox() {
    run(async |cx| {
        let trek = open(cx);
        test_clock(&trek, cx);
        connection(&trek, cx, false);
        let id = trek.send(cx, "mock:offline fix the parser");
        wait_offline(&trek, cx, &id).await;
        // Read, with another thread on screen: its project row says it, not "Paused".
        trek.update(cx, |ws, cx| ws.navigate(Route::Basecamp, cx));
        trek.render(cx);
        assert!(trek.visible(cx, format!("live-line-offline-{id}")));
        assert!(!trek.visible(cx, format!("live-line-paused-{id}")));
        assert!(
            !trek.visible(cx, format!("inbox-{id}")),
            "read: not in the Inbox"
        );

        // Unread, it's in the Inbox as news: "Offline", never failed or finished, and nothing
        // the Dock badge counts.
        trek.update(cx, |ws, cx| {
            ws.store.update_thread(&id, |t| t.last_seen_at = 0).unwrap();
            ws.reload(cx);
        });
        trek.render(cx);
        let why = trek.read(cx, |ws, _| ws.why_needs_you(&id));
        assert_eq!(why, Some(Why::Offline));
        assert_eq!(why.unwrap().words(), "Offline");
        assert!(trek.visible(cx, format!("inbox-offline-{id}")));
        for not in ["failed", "finished", "needs"] {
            assert!(!trek.visible(cx, format!("inbox-{not}-{id}")), "{not}");
        }
        assert!(trek.read(cx, |ws, _| {
            ws.needing_you().iter().all(|(_, why)| !why.calls_for_you())
        }));
    });
}

#[test]
fn resends_that_fail_again_give_up_after_five_tries_as_one_failure() {
    run(async |cx| {
        let trek = open(cx);
        test_clock(&trek, cx);
        // The Mac is online, but the agent's API stays out of reach.
        connection(&trek, cx, true);
        let id = trek.send(cx, "mock:offline add the endpoint");
        wait_offline(&trek, cx, &id).await;
        let thread = id.clone();
        skip_until(&trek, cx, &id, "a resend to fail again", |ws| {
            ws.pause(&thread).is_some_and(|p| p.offline && p.tries == 1)
        })
        .await;
        // Each try waits longer; the fifth that fails again is the last.
        let thread = id.clone();
        skip_until(&trek, cx, &id, "recovery to give up", |ws| {
            ws.thread(&thread)
                .is_some_and(|t| t.run_state == RunState::Failed)
        })
        .await;
        trek.wait_done(cx, &id, RunState::Failed).await;
        assert!(pause(&trek, cx, &id).is_none());
        let continues = said(&trek, cx, &id)
            .iter()
            .filter(|t| *t == CONTINUE)
            .count();
        assert_eq!(continues, trek_core::recover::MAX_TRIES as usize);
        let items = trek.items(cx, &id);
        assert!(
            matches!(items.last(), Some(Item::Error { text })
                if text.contains("ENOTFOUND") && text.contains("Trek tried again 5 times and gave up")),
            "{items:?}"
        );
        // Six stops, the last of them the one failure.
        let stops = stops(&trek, cx, &id);
        assert_eq!(stops.len(), 6);
        assert_eq!(stops.iter().filter(|f| **f).count(), 1);
        assert_eq!(stops.last(), Some(&true));
        let failed = trek
            .read(cx, |ws, _| ws.store.failed_turns(0, i64::MAX))
            .unwrap();
        assert_eq!(failed.len(), 1);
        assert!(
            failed[0]
                .reason
                .as_deref()
                .is_some_and(|r| r.contains("ENOTFOUND"))
        );
    });
}

#[test]
fn half_an_hour_without_the_connection_fails_the_turn() {
    run(async |cx| {
        let trek = open(cx);
        test_clock(&trek, cx);
        connection(&trek, cx, false);
        let id = trek.send(cx, "mock:offline write the docs");
        wait_offline(&trek, cx, &id).await;
        skip(cx, 31 * 60);
        trek.wait_done(cx, &id, RunState::Failed).await;
        assert!(pause(&trek, cx, &id).is_none());
        assert_eq!(said(&trek, cx, &id), ["mock:offline write the docs"]);
        let items = trek.items(cx, &id);
        assert!(
            matches!(items.last(), Some(Item::Error { text }) if text.contains("waited 30 minutes")),
            "{items:?}"
        );
        // Its one stop failed after all: nothing was added for it.
        assert_eq!(stops(&trek, cx, &id), [true]);
    });
}

#[test]
fn a_crashed_agent_is_restarted_once_and_carries_on() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.send(cx, "mock:crash look at the bug");
        let thread = id.clone();
        trek.wait(cx, "the restarted agent to answer", |ws| {
            ws.live.get(&thread).is_some_and(|l| {
                l.turn_started.is_none()
                    && l.items
                        .iter()
                        .any(|i| matches!(i, Item::User { text, .. } if text == CONTINUE))
                    && matches!(l.items.last(), Some(Item::TurnEnd { .. }))
            })
        })
        .await;
        assert_eq!(trek.run_state(cx, &id), RunState::Idle);
        assert_eq!(
            said(&trek, cx, &id),
            ["mock:crash look at the bug", CONTINUE]
        );
        let items = trek.items(cx, &id);
        assert!(
            !items.iter().any(|i| matches!(i, Item::Error { .. })),
            "{items:?}"
        );
        assert!(
            items.iter().any(|i| matches!(i, Item::Notice { text }
                if text.starts_with("Mock exited unexpectedly") && text.contains("Trek restarted"))),
            "{items:?}"
        );
        assert_eq!(stops(&trek, cx, &id), [false]);
    });
}

#[test]
fn an_answer_cut_off_at_its_output_limit_is_continued_once() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.send(cx, "mock:overflow explain the module");
        let thread = id.clone();
        trek.wait(cx, "the continued answer", |ws| {
            ws.live.get(&thread).is_some_and(|l| {
                l.turn_started.is_none() && matches!(l.items.last(), Some(Item::TurnEnd { .. }))
            })
        })
        .await;
        assert_eq!(trek.run_state(cx, &id), RunState::Idle);
        assert_eq!(
            said(&trek, cx, &id),
            ["mock:overflow explain the module", CONTINUE]
        );
        assert!(
            trek.items(cx, &id)
                .iter()
                .any(|i| matches!(i, Item::Notice { text }
            if text.contains("output limit") && text.contains("Trek asked it to carry on")))
        );
        assert_eq!(stops(&trek, cx, &id), [false]);
    });
}

#[test]
fn a_user_stop_is_never_a_failure() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.send(cx, "mock:long tell me everything");
        let thread = id.clone();
        trek.wait(cx, "the turn to start", |ws| ws.turn_running(&thread))
            .await;
        trek.update(cx, |ws, cx| ws.interrupt(&id, cx));
        trek.wait_done(cx, &id, RunState::Idle).await;
        assert!(stops(&trek, cx, &id).iter().all(|f| !f));
        assert!(
            trek.read(cx, |ws, _| ws.store.failed_turns(0, i64::MAX))
                .unwrap()
                .is_empty()
        );
    });
}
