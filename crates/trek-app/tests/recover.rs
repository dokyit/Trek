//! Turns that fail for a reason that passes are taken up again by Trek itself: the network
//! (the thread waits offline, trying again for two hours), a crashed agent
//! (restarted once on its session) and the output limit (told to continue, once). A turn only
//! counts as failed once recovery gives up, and a retry adds no row to the transcript. The mock
//! plays each: `mock:offline` fails every turn of its session until `reconnect`
//! (`mock:offline:4` the next four), `mock:drops` loses the network twice with a step between,
//! `mock:untaken` fails a prompt before taking it, `mock:busy` answers 529, `mock:turned-down`
//! 400, `mock:crash` and `mock:overflow` fail once.

mod common;

use common::{Trek, open, run};
use gpui_kit::TestAppContext;
use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;
use trek_app::workspace::attention::Why;
use trek_app::workspace::{Clock, Route};
use trek_core::limit::{CONTINUE, Pause};
use trek_core::store::{Activity, Item, Thread, now_ms};
use trek_core::{AgentId, RunState};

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

/// What the thread's agent was sent and took, oldest first.
fn took(trek: &Trek, cx: &TestAppContext, id: &str) -> Vec<String> {
    trek_agents::mock::remembered(&session(trek, cx, id))
}

/// The transcript's rows that aren't the agent's work, by kind: a retry must add none.
fn rows(trek: &Trek, cx: &TestAppContext, id: &str) -> Vec<&'static str> {
    trek.items(cx, id)
        .iter()
        .filter_map(|i| match i {
            Item::User { .. } => Some("user"),
            Item::Notice { .. } => Some("note"),
            Item::Error { .. } => Some("error"),
            _ => None,
        })
        .collect()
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
    for _ in 0..3_000 {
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

/// "Try now" until the wait is `tries` tries into its outage, without the clock moving: a long
/// wait that began while the connection was there all along.
async fn try_now_until(trek: &Trek, cx: &mut TestAppContext, id: &str, tries: u32) {
    for n in 1..=tries {
        trek.update(cx, |ws, cx| ws.retry_offline_now(id, cx));
        let thread = id.to_string();
        trek.wait(cx, "the try to fail", |ws| {
            ws.pause(&thread).is_some_and(|p| p.offline && p.tries == n)
                && !ws.turn_running(&thread)
        })
        .await;
    }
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
        assert!(trek.visible(cx, "offline-retry") && trek.visible(cx, "offline-stop"));
        assert!(!trek.visible(cx, "limit-switch"));
        assert_eq!(stops(&trek, cx, &id), [false]);

        // Still down: Trek keeps looking (at 15 s and 45 s, each one a try), and sends nothing.
        skip(cx, 90);
        assert_eq!(said(&trek, cx, &id), ["mock:offline fix the parser"]);
        assert!(pause(&trek, cx, &id).is_some_and(|p| p.offline && p.tries == 2));

        // Back: the agent is sent its message again, which it showed no sign of having.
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
        assert_eq!(said(&trek, cx, &id), ["mock:offline fix the parser"]);
        assert_eq!(took(&trek, cx, &id), ["mock:offline fix the parser"; 2]);
        assert_eq!(rows(&trek, cx, &id), ["user", "note"]);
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

/// How many tries one outage gets before recovery gives up.
fn all_tries() -> usize {
    (0..)
        .take_while(|n| trek_core::recover::next_try(0, *n).is_some())
        .count()
}

/// The turn went again and ended well.
fn finished(ws: &trek_app::workspace::Workspace, id: &str) -> bool {
    ws.pause(id).is_none()
        && !ws.turn_running(id)
        && (ws.live.get(id)).is_some_and(|l| matches!(l.items.last(), Some(Item::TurnEnd { .. })))
}

#[test]
fn a_network_that_fails_again_and_again_adds_nothing_to_the_transcript() {
    run(async |cx| {
        let trek = open(cx);
        test_clock(&trek, cx);
        connection(&trek, cx, true);
        let id = trek.send(cx, "mock:offline:4 fix the parser");
        wait_offline(&trek, cx, &id).await;
        let thread = id.clone();
        skip_until(&trek, cx, &id, "a try to get through", |ws| {
            finished(ws, &thread)
        })
        .await;
        assert_eq!(trek.run_state(cx, &id), RunState::Idle);
        // Four tries, and nothing added for any: the message, one note, the answer.
        assert_eq!(rows(&trek, cx, &id), ["user", "note"]);
        assert_eq!(said(&trek, cx, &id), ["mock:offline:4 fix the parser"]);
        assert_eq!(took(&trek, cx, &id), ["mock:offline:4 fix the parser"; 5]);
        assert_eq!(stops(&trek, cx, &id), [false; 4]);
    });
}

#[test]
fn an_outage_after_work_was_done_starts_afresh() {
    run(async |cx| {
        let trek = open(cx);
        test_clock(&trek, cx);
        connection(&trek, cx, true);
        // The network goes; Trek carries on; a step is done; the network goes again.
        let id = trek.send(cx, "mock:drops open the pull request");
        wait_offline(&trek, cx, &id).await;
        let thread = id.clone();
        skip_until(&trek, cx, &id, "the second drop", |ws| {
            ws.live
                .get(&thread)
                .is_some_and(|l| l.items.iter().any(|i| matches!(i, Item::Tool { .. })))
                && ws.pause(&thread).is_some_and(|p| p.offline)
        })
        .await;
        // A new outage, not the first one's second try: short waits, two more hours.
        assert_eq!(pause(&trek, cx, &id).unwrap().tries, 0);
        let thread = id.clone();
        skip_until(&trek, cx, &id, "the turn to finish", |ws| {
            finished(ws, &thread)
        })
        .await;
        assert_eq!(said(&trek, cx, &id), ["mock:drops open the pull request"]);
        // The message again while nothing was done with it; "continue" once a step was.
        let asked = "mock:drops open the pull request";
        assert_eq!(took(&trek, cx, &id), [asked, asked, CONTINUE]);
        assert_eq!(rows(&trek, cx, &id), ["user", "note", "note"]);
    });
}

#[test]
fn a_message_queued_behind_the_failed_turn_goes_once() {
    run(async |cx| {
        let trek = open(cx);
        test_clock(&trek, cx);
        connection(&trek, cx, true);
        let id = trek.send(cx, "mock:offline:2 fix the parser");
        wait_offline(&trek, cx, &id).await;
        trek.update(cx, |ws, cx| {
            ws.store
                .update_thread(&id, |t| {
                    let queued = trek_core::limit::Queued::new("and add docs", vec![]);
                    t.paused.as_mut().unwrap().queued.push(queued);
                })
                .unwrap();
            ws.reload(cx);
        });
        let thread = id.clone();
        skip_until(&trek, cx, &id, "a try to get through", |ws| {
            finished(ws, &thread)
        })
        .await;
        // The first message gets through, then the queued one goes, each once.
        let thread = id.clone();
        trek.wait(cx, "the queued message's turn", |ws| {
            finished(ws, &thread) && ws.queued(&thread) == 0
        })
        .await;
        let first = "mock:offline:2 fix the parser";
        assert_eq!(said(&trek, cx, &id), [first, "and add docs"]);
        assert_eq!(took(&trek, cx, &id), [first, first, first, "and add docs"]);
    });
}

/// `text` waits in the offline pause of `id`, as a message queued behind the failed turn does.
fn queue_while_offline(trek: &Trek, cx: &mut TestAppContext, id: &str, text: &str) {
    trek.update(cx, |ws, cx| {
        ws.store
            .update_thread(id, |t| {
                let queued = trek_core::limit::Queued::new(text, vec![]);
                t.paused.as_mut().unwrap().queued.push(queued);
            })
            .unwrap();
        ws.reload(cx);
    });
}

/// A message from another thread's agent that never got through goes again only while that agent may
/// still write here. Otherwise it's a row, and with nothing else to go on with the thread rests.
#[test]
fn what_another_threads_agent_sent_goes_again_only_while_it_may_write_here() {
    run(async |cx| {
        let trek = open(cx);
        test_clock(&trek, cx);
        connection(&trek, cx, true);
        let (from, id) = (trek.quiet_thread(cx), trek.quiet_thread(cx));
        trek.update(cx, |ws, cx| {
            ws.settings.permissions.other_threads = trek_core::settings::OtherThreads::Project;
            ws.send_to_thread(&from, &id, Some("mock:offline fix the parser"), None, cx)
        })
        .expect("sent");
        wait_offline(&trek, cx, &id).await;
        let before = took(&trek, cx, &id).len();
        trek.update(cx, |ws, cx| {
            let level = trek_core::HandHolding::FullAccess;
            ws.store
                .update_thread(&id, |t| t.hand_holding = level)
                .unwrap();
            ws.reload(cx);
            ws.retry_offline_now(&id, cx);
        });
        cx.run_until_parked();
        trek.read(cx, |ws, _| {
            assert!(ws.pause(&id).is_none() && !ws.turn_running(&id));
            let waits: Vec<&str> = ws.live[&id].queued.iter().map(|q| q.words()).collect();
            assert_eq!(waits, ["mock:offline fix the parser"]);
            assert!(ws.store.awaited_replies().unwrap().is_empty());
        });
        assert_eq!(took(&trek, cx, &id).len(), before);
    });
}

/// Sent into a turn the user began, it's held by itself: the user's work goes on.
#[test]
fn a_turn_the_user_began_goes_on_without_what_is_held() {
    run(async |cx| {
        let trek = open(cx);
        test_clock(&trek, cx);
        connection(&trek, cx, true);
        let from = trek.quiet_thread(cx);
        let id = trek.quiet_thread(cx);
        trek.send(cx, "mock:offline look at the bug");
        wait_offline(&trek, cx, &id).await;
        trek.update(cx, |ws, cx| {
            ws.settings.permissions.other_threads = trek_core::settings::OtherThreads::Project;
            let sender = trek_core::queue::Sender {
                thread: from,
                name: "Parser".into(),
            };
            let sent = trek_core::queue::Queued::from_peer(sender, "and the docs");
            ws.store
                .update_thread(&id, |t| {
                    t.hand_holding = trek_core::HandHolding::FullAccess;
                    let p = t.paused.as_mut().unwrap();
                    p.take_unsent();
                    p.send_again(vec![trek_core::queue::Unheard::new(
                        vec![sent.clone()],
                        sent,
                    )]);
                })
                .unwrap();
            ws.reload(cx);
            ws.retry_offline_now(&id, cx);
            assert!(ws.turn_running(&id));
            let waits: Vec<&str> = ws.live[&id].queued.iter().map(|q| q.words()).collect();
            assert_eq!(waits, ["and the docs"]);
        });
    });
}

/// The agent crashed before it showed it had the message its turn began with, which is held now:
/// it isn't started again for nothing, and the message is a row once the thread goes on.
#[test]
fn a_crash_starts_no_agent_again_for_a_message_that_is_held() {
    run(async |cx| {
        let trek = open(cx);
        let (from, id) = (trek.quiet_thread(cx), trek.quiet_thread(cx));
        trek.update(cx, |ws, cx| {
            ws.settings.permissions.other_threads = trek_core::settings::OtherThreads::Project;
            ws.send_to_thread(&from, &id, Some("mock:long 600s"), None, cx)
                .expect("sent");
            let level = trek_core::HandHolding::FullAccess;
            ws.store
                .update_thread(&id, |t| t.hand_holding = level)
                .unwrap();
            ws.reload(cx);
            let error = "Mock exited unexpectedly".into();
            let events = vec![
                trek_agents::AgentEvent::Error(error),
                trek_agents::AgentEvent::Exited,
            ];
            ws.apply_events(&id, events, cx);
            assert!(!ws.turn_running(&id));
        });
        assert!(!said(&trek, cx, &id).iter().any(|m| m == CONTINUE));
        trek.update(cx, |ws, cx| {
            ws.send_to(&id, "explain the startup".into(), vec![], cx);
            let waits: Vec<&str> = ws.live[&id].queued.iter().map(|q| q.words()).collect();
            assert_eq!(waits, ["mock:long 600s"]);
        });
        trek.wait_done(cx, &id, RunState::Idle).await;
    });
}

/// Codex refusing `turn/start` never has the message. Sent from the queue as the connection
/// came back and refused again, it must still get there.
#[test]
fn a_queued_message_the_agent_never_took_goes_again() {
    run(async |cx| {
        let trek = open(cx);
        test_clock(&trek, cx);
        connection(&trek, cx, true);
        let id = trek.send(cx, "mock:drops open the pull request");
        wait_offline(&trek, cx, &id).await;
        let thread = id.clone();
        skip_until(&trek, cx, &id, "the drop after a step", |ws| {
            ws.live
                .get(&thread)
                .is_some_and(|l| l.items.iter().any(|i| matches!(i, Item::Tool { .. })))
                && ws.pause(&thread).is_some_and(|p| p.offline)
        })
        .await;
        queue_while_offline(&trek, cx, &id, "mock:untaken and add docs");
        let thread = id.clone();
        skip_until(&trek, cx, &id, "the queued message to get through", |ws| {
            finished(ws, &thread)
        })
        .await;
        let asked = "mock:drops open the pull request";
        assert_eq!(said(&trek, cx, &id), [asked, "mock:untaken and add docs"]);
        assert_eq!(
            took(&trek, cx, &id).last().map(String::as_str),
            Some("mock:untaken and add docs"),
            "{:?}",
            took(&trek, cx, &id)
        );
        // Two drops of the first turn (a note each), then the queued message and its own note.
        assert_eq!(
            rows(&trek, cx, &id),
            ["user", "note", "note", "user", "note"]
        );
    });
}

#[test]
fn a_first_message_the_agent_never_took_goes_again() {
    run(async |cx| {
        let trek = open(cx);
        test_clock(&trek, cx);
        connection(&trek, cx, true);
        let id = trek.send(cx, "mock:untaken:3 fix the parser");
        wait_offline(&trek, cx, &id).await;
        let thread = id.clone();
        skip_until(&trek, cx, &id, "a try to get through", |ws| {
            finished(ws, &thread)
        })
        .await;
        assert_eq!(said(&trek, cx, &id), ["mock:untaken:3 fix the parser"]);
        assert_eq!(took(&trek, cx, &id), ["mock:untaken:3 fix the parser"]);
        assert_eq!(rows(&trek, cx, &id), ["user", "note"]);
    });
}

#[test]
fn an_overloaded_server_is_tried_again_without_new_messages() {
    run(async |cx| {
        let trek = open(cx);
        test_clock(&trek, cx);
        connection(&trek, cx, true);
        let id = trek.send(cx, "mock:busy:3 fix the parser");
        wait_offline(&trek, cx, &id).await;
        let thread = id.clone();
        skip_until(&trek, cx, &id, "a try to get through", |ws| {
            finished(ws, &thread)
        })
        .await;
        assert_eq!(said(&trek, cx, &id), ["mock:busy:3 fix the parser"]);
        assert_eq!(rows(&trek, cx, &id), ["user", "note"]);
        assert_eq!(stops(&trek, cx, &id), [false; 3]);
    });
}

#[test]
fn a_server_that_stays_overloaded_is_given_up_on_within_half_an_hour() {
    run(async |cx| {
        let trek = open(cx);
        test_clock(&trek, cx);
        connection(&trek, cx, true);
        let began = trek.read(cx, |ws, _| ws.now());
        let id = trek.send(cx, "mock:busy:100 fix the parser");
        wait_offline(&trek, cx, &id).await;
        let thread = id.clone();
        skip_until(&trek, cx, &id, "recovery to give up", |ws| {
            ws.thread(&thread)
                .is_some_and(|t| t.run_state == RunState::Failed)
        })
        .await;
        let waited = trek.read(cx, |ws, _| ws.now()) - began;
        assert!((27 * 60_000..35 * 60_000).contains(&waited), "{waited}");
        let tries = trek_core::recover::SERVER_TRIES as usize;
        assert_eq!(stops(&trek, cx, &id).len(), tries + 1);
        assert_eq!(said(&trek, cx, &id), ["mock:busy:100 fix the parser"]);
        assert_eq!(rows(&trek, cx, &id), ["user", "error"]);
    });
}

#[test]
fn a_server_that_refuses_the_request_fails_as_before() {
    run(async |cx| {
        let trek = open(cx);
        test_clock(&trek, cx);
        connection(&trek, cx, true);
        let id = trek.send(cx, "mock:turned-down fix the parser");
        trek.wait_done(cx, &id, RunState::Failed).await;
        skip(cx, 10 * 60);
        assert!(pause(&trek, cx, &id).is_none());
        assert_eq!(took(&trek, cx, &id), ["mock:turned-down fix the parser"]);
        assert_eq!(rows(&trek, cx, &id), ["user", "error"]);
        assert_eq!(stops(&trek, cx, &id), [true]);
    });
}

#[test]
fn the_connection_coming_back_between_tries_goes_at_once() {
    run(async |cx| {
        let trek = open(cx);
        test_clock(&trek, cx);
        let up = connection(&trek, cx, false);
        let id = trek.send(cx, "mock:offline fix the parser");
        wait_offline(&trek, cx, &id).await;
        // Long enough down that the tries are five minutes apart.
        skip(cx, 20 * 60);
        let p = pause(&trek, cx, &id).unwrap();
        assert!(p.tries >= 5, "{p:?}");
        // Just after a try, so the next is nearly five minutes off.
        for _ in 0..60 {
            let now = trek.read(cx, |ws, _| ws.now());
            if pause(&trek, cx, &id).unwrap().resets_at.unwrap() > now + 4 * 60_000 {
                break;
            }
            skip(cx, 5);
        }
        trek_agents::mock::reconnect(&session(&trek, cx, &id));
        up.set(true);
        skip(cx, 20);
        let thread = id.clone();
        trek.wait(cx, "the turn to go again and finish", |ws| {
            finished(ws, &thread)
        })
        .await;
        assert_eq!(said(&trek, cx, &id), ["mock:offline fix the parser"]);
    });
}

/// The connection came back before this wait began, so no look ever finds it gone and back.
#[test]
fn a_wait_that_begins_with_the_connection_back_goes_at_the_first_look() {
    run(async |cx| {
        let trek = open(cx);
        test_clock(&trek, cx);
        connection(&trek, cx, true);
        let id = trek.send(cx, "mock:offline:4 fix the parser");
        wait_offline(&trek, cx, &id).await;
        try_now_until(&trek, cx, &id, 3).await;
        let p = pause(&trek, cx, &id).unwrap();
        let now = trek.read(cx, |ws, _| ws.now());
        assert!(p.resets_at.unwrap() >= now + 100_000, "{p:?}");
        skip(cx, 20);
        assert!(pause(&trek, cx, &id).is_none());
        let thread = id.clone();
        trek.wait(cx, "the turn to go again and finish", |ws| {
            finished(ws, &thread)
        })
        .await;
    });
}

/// The Mac is online and the agent still can't get through: the first look isn't believed twice,
/// or it would be tried every 15 s and given up on in minutes.
#[test]
fn a_try_that_went_early_and_failed_waits_its_turn() {
    run(async |cx| {
        let trek = open(cx);
        test_clock(&trek, cx);
        let up = connection(&trek, cx, true);
        let id = trek.send(cx, "mock:offline fix the parser");
        wait_offline(&trek, cx, &id).await;
        try_now_until(&trek, cx, &id, 3).await;
        skip(cx, 20);
        let thread = id.clone();
        trek.wait(cx, "the early try to fail", |ws| {
            ws.pause(&thread).is_some_and(|p| p.offline && p.tries == 4)
                && !ws.turn_running(&thread)
        })
        .await;
        let sent = took(&trek, cx, &id).len();
        skip(cx, 4 * 60);
        assert_eq!(took(&trek, cx, &id).len(), sent);
        assert_eq!(pause(&trek, cx, &id).unwrap().tries, 4);
        // Seen gone and back, it goes at once; that try fails too, and the wait it leaves
        // began online, so it has its one early go. Then it waits its turn again.
        up.set(false);
        skip(cx, 20);
        up.set(true);
        let thread = id.clone();
        skip_until(&trek, cx, &id, "both tries to fail", |ws| {
            ws.pause(&thread).is_some_and(|p| p.offline && p.tries == 6)
                && !ws.turn_running(&thread)
        })
        .await;
        skip(cx, 4 * 60);
        assert_eq!(pause(&trek, cx, &id).unwrap().tries, 6);
    });
}

/// The server answered: that the Mac can reach it says nothing about whether it can serve.
#[test]
fn a_server_wait_is_not_cut_short_by_the_connection() {
    run(async |cx| {
        let trek = open(cx);
        test_clock(&trek, cx);
        connection(&trek, cx, true);
        let id = trek.send(cx, "mock:busy:100 fix the parser");
        wait_offline(&trek, cx, &id).await;
        try_now_until(&trek, cx, &id, 3).await;
        skip(cx, 60);
        assert_eq!(pause(&trek, cx, &id).unwrap().tries, 3);
        assert_eq!(stops(&trek, cx, &id).len(), 4);
    });
}

/// Two agents' threads wait, and one provider's look takes its time: the other's goes without it.
#[test]
fn a_look_that_is_slow_to_answer_holds_up_no_other() {
    run(async |cx| {
        let trek = open(cx);
        test_clock(&trek, cx);
        let (up, hang) = (Rc::new(Cell::new(false)), Rc::new(Cell::new(false)));
        let (looks, slow) = (up.clone(), hang.clone());
        // Looks that never come back: their senders are kept, so they don't read as "no".
        let held = std::cell::RefCell::new(vec![]);
        trek.update(cx, move |ws, _| {
            ws.online_probe = Some(Rc::new(move |agent| {
                let (tx, rx) = async_channel::bounded(1);
                match *agent == AgentId::Codex {
                    true if slow.get() => held.borrow_mut().push(tx),
                    true => drop(tx.try_send(false)),
                    false => drop(tx.try_send(looks.get())),
                }
                rx
            }))
        });
        let one = trek.send(cx, "mock:offline fix the parser");
        wait_offline(&trek, cx, &one).await;
        trek.update(cx, |ws, cx| ws.new_thread(cx));
        trek.render(cx);
        let two = trek.send(cx, "mock:offline write the docs");
        wait_offline(&trek, cx, &two).await;
        // The one looked at first becomes another provider's, never run here.
        let (first, second) = trek.update(cx, |ws, _| {
            let mine = |t: &&mut Thread| t.id == one || t.id == two;
            let first = ws.threads.iter_mut().find(mine).unwrap();
            first.agent = AgentId::Codex;
            let first = first.id.clone();
            let second = [&one, &two].into_iter().find(|id| **id != first);
            (first, second.unwrap().clone())
        });
        // Down long enough that the tries are five minutes apart, then just after one.
        skip(cx, 20 * 60);
        for _ in 0..60 {
            let now = trek.read(cx, |ws, _| ws.now());
            if pause(&trek, cx, &second).unwrap().resets_at.unwrap() > now + 4 * 60_000 {
                break;
            }
            skip(cx, 5);
        }
        trek_agents::mock::reconnect(&session(&trek, cx, &second));
        hang.set(true);
        up.set(true);
        skip(cx, 20);
        assert!(pause(&trek, cx, &second).is_none());
        assert!(pause(&trek, cx, &first).is_some_and(|p| p.offline));
        let thread = second.clone();
        trek.wait(cx, "the turn to go again and finish", |ws| {
            finished(ws, &thread)
        })
        .await;
    });
}

#[test]
fn stop_ends_the_wait_for_the_connection() {
    run(async |cx| {
        let trek = open(cx);
        test_clock(&trek, cx);
        let up = connection(&trek, cx, false);
        let id = trek.send(cx, "mock:offline fix the parser");
        wait_offline(&trek, cx, &id).await;
        trek.render(cx);
        trek.click(cx, "offline-stop");
        assert!(pause(&trek, cx, &id).is_none());
        assert!(
            matches!(trek.items(cx, &id).last(), Some(Item::Notice { text })
                if text.starts_with("Stopped waiting"))
        );
        // The agent never had it: it's back in the composer.
        assert_eq!(trek.composer_text(cx), "mock:offline fix the parser");
        // The network comes back to nothing: it isn't tried again.
        trek_agents::mock::reconnect(&session(&trek, cx, &id));
        up.set(true);
        skip(cx, 20 * 60);
        assert_eq!(said(&trek, cx, &id), ["mock:offline fix the parser"]);
        assert_eq!(trek.run_state(cx, &id), RunState::Idle);
    });
}

/// Stopped from the phone or by an agent, with another thread on screen: no composer to take
/// the message then, so it's there when the thread is shown again.
#[test]
fn a_message_given_back_off_screen_waits_for_the_thread() {
    run(async |cx| {
        let trek = open(cx);
        test_clock(&trek, cx);
        connection(&trek, cx, false);
        let id = trek.send(cx, "mock:offline fix the parser");
        wait_offline(&trek, cx, &id).await;
        trek.update(cx, |ws, cx| ws.navigate(Route::Basecamp, cx));
        trek.render(cx);
        trek.update(cx, |ws, cx| ws.interrupt(&id, cx));
        trek.render(cx);
        trek.update(cx, |ws, cx| ws.navigate(Route::Thread(id.clone()), cx));
        trek.render(cx);
        assert_eq!(trek.composer_text(cx), "mock:offline fix the parser");
    });
}

#[test]
fn a_new_message_ends_the_wait_and_goes() {
    run(async |cx| {
        let trek = open(cx);
        test_clock(&trek, cx);
        connection(&trek, cx, false);
        let id = trek.send(cx, "mock:offline fix the parser");
        wait_offline(&trek, cx, &id).await;
        trek_agents::mock::reconnect(&session(&trek, cx, &id));
        trek.update(cx, |ws, cx| {
            ws.send_to(&id, "try the docs instead".into(), vec![], cx)
        });
        let thread = id.clone();
        trek.wait(cx, "the new message's turn", |ws| finished(ws, &thread))
            .await;
        skip(cx, 20 * 60);
        assert_eq!(
            said(&trek, cx, &id),
            ["mock:offline fix the parser", "try the docs instead"]
        );
        // The agent showed no sign of the first: it goes along with the new one.
        let sent = took(&trek, cx, &id).pop().unwrap();
        assert!(
            sent.contains("mock:offline fix the parser") && sent.ends_with("try the docs instead"),
            "{sent}"
        );
    });
}

#[test]
fn two_hours_of_resends_that_fail_give_up_as_one_failure() {
    run(async |cx| {
        let trek = open(cx);
        test_clock(&trek, cx);
        // The Mac is online, but the agent's API stays out of reach.
        connection(&trek, cx, true);
        let began = trek.read(cx, |ws, _| ws.now());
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
        // Two hours, all but the one wait the look cut short.
        let waited = trek.read(cx, |ws, _| ws.now()) - began;
        assert!(waited > 115 * 60_000, "{waited}");
        assert!(pause(&trek, cx, &id).is_none());
        assert_eq!(said(&trek, cx, &id), ["mock:offline add the endpoint"]);
        assert_eq!(took(&trek, cx, &id).len(), all_tries() + 1);
        assert_eq!(rows(&trek, cx, &id), ["user", "error"]);
        let items = trek.items(cx, &id);
        assert!(
            matches!(items.last(), Some(Item::Error { text })
                if text.contains("ENOTFOUND") && text.contains("kept trying and gave up")),
            "{items:?}"
        );
        // A stop for each try and the first, the last of them the one failure.
        let stops = stops(&trek, cx, &id);
        assert_eq!(stops.len(), all_tries() + 1);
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
fn two_hours_without_the_connection_fails_the_turn() {
    run(async |cx| {
        let trek = open(cx);
        test_clock(&trek, cx);
        connection(&trek, cx, false);
        let id = trek.send(cx, "mock:offline write the docs");
        wait_offline(&trek, cx, &id).await;
        // An hour and a half in, still waiting.
        skip(cx, 90 * 60);
        assert!(pause(&trek, cx, &id).is_some_and(|p| p.offline));
        skip(cx, 31 * 60);
        trek.wait_done(cx, &id, RunState::Failed).await;
        assert!(pause(&trek, cx, &id).is_none());
        assert_eq!(said(&trek, cx, &id), ["mock:offline write the docs"]);
        let items = trek.items(cx, &id);
        assert!(
            matches!(items.last(), Some(Item::Error { text }) if text.contains("kept trying and gave up")),
            "{items:?}"
        );
        assert_eq!(rows(&trek, cx, &id), ["user", "error"]);
        assert_eq!(trek.composer_text(cx), "mock:offline write the docs");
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
                l.turn_started.is_none() && matches!(l.items.last(), Some(Item::TurnEnd { .. }))
            })
        })
        .await;
        assert_eq!(trek.run_state(cx, &id), RunState::Idle);
        assert_eq!(said(&trek, cx, &id), ["mock:crash look at the bug"]);
        assert_eq!(
            took(&trek, cx, &id),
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
        assert_eq!(said(&trek, cx, &id), ["mock:overflow explain the module"]);
        assert_eq!(
            took(&trek, cx, &id),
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
