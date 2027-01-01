//! What one thread's agent sends another (`send_to_thread`): into the running turn, after it, or
//! in its place; waiting with its sender's name when it must, and never in the user's message box.
//! The user's Stop, a failure, a question, a usage limit and a restart, each with messages
//! waiting. And the drafts older versions left behind (`workspace::old_drafts`).

mod common;

use common::{Trek, launch, mock, new_project, open, open_with, run, settings, store_items};
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{ElementId, TestAppContext};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;
use trek_agents::{AgentEvent, Decision, Prompt};
use trek_app::workspace::{Clock, Route, STOP_GRACE, UndoAction, WorkspaceEvent};
use trek_core::limit::RESUME_GRACE_MS;
use trek_core::lineage::MAX_PER_REQUEST;
use trek_core::permission_rules::{PermissionRule, RuleAction, RuleKind};
use trek_core::settings::{FollowUp, OnUsageLimit, OtherThreads, Settings};
use trek_core::store::{Item, Store, ToolStatus, Unsent, now_ms};
use trek_core::{AgentId, Effort, HandHolding, RunState};

/// The name of the thread that sends (no word in it the mock plays: it's in what it's given).
const SENDER: &str = "Release notes";

/// Name thread `id`.
fn name(trek: &Trek, cx: &mut TestAppContext, id: &str, title: &str) {
    trek.update(cx, |ws, cx| {
        ws.store
            .update_thread(id, |t| t.title = title.into())
            .expect("title");
        ws.reload(cx);
    });
}

/// A thread at work on `prompt`, on screen, and the thread whose agent started it.
async fn at_work(trek: &Trek, cx: &mut TestAppContext, prompt: &str) -> (String, String) {
    let starter = trek.quiet_thread(cx);
    name(trek, cx, &starter, SENDER);
    let id = trek
        .update(cx, |ws, cx| {
            let call = json!({ "prompt": prompt, "title": "Build it", "notify": false });
            ws.start_agent_thread(&starter, &call, cx)
        })
        .expect("a thread");
    trek.update(cx, |ws, cx| ws.navigate(Route::Thread(id.clone()), cx));
    trek.render(cx);
    let tid = id.clone();
    trek.wait(cx, "its turn to be under way", move |ws| {
        ws.turn_running(&tid)
            && ws.live[&tid]
                .items
                .iter()
                .any(|i| matches!(i, Item::Tool { .. }))
    })
    .await;
    (starter, id)
}

/// A turn that goes on until something ends it.
async fn long_turn(trek: &Trek, cx: &mut TestAppContext) -> (String, String) {
    at_work(trek, cx, "mock:long 600s").await
}

fn try_tell(
    trek: &Trek,
    cx: &mut TestAppContext,
    (from, to): (&str, &str),
    text: &str,
    when: Option<&str>,
) -> Result<Value, String> {
    let sent = trek.update(cx, |ws, cx| {
        ws.send_to_thread(from, to, Some(text), when, cx)
    });
    cx.run_until_parked();
    sent
}

/// Send `text` from one thread's agent to another, and what it's told became of it.
fn tell(
    trek: &Trek,
    cx: &mut TestAppContext,
    from_to: (&str, &str),
    text: &str,
    when: Option<&str>,
) -> String {
    let sent = try_tell(trek, cx, from_to, text, when).expect("sent");
    assert!(sent["note"].as_str().is_some_and(|n| !n.is_empty()));
    sent["delivery"].as_str().expect("a delivery").to_string()
}

/// End `id`'s turn as its agent would, with whatever else comes with that.
fn end_turn(trek: &Trek, cx: &mut TestAppContext, id: &str, and: Vec<AgentEvent>) {
    trek.update(cx, |ws, cx| {
        let mut events = vec![AgentEvent::TurnComplete { error: None }];
        events.extend(and);
        ws.apply_events(id, events, cx)
    });
    cx.run_until_parked();
}

fn fail_turn(trek: &Trek, cx: &mut TestAppContext, id: &str) {
    trek.update(cx, |ws, cx| {
        let error = Some("The build tool went away.".into());
        ws.apply_events(id, vec![AgentEvent::TurnComplete { error }], cx)
    });
    cx.run_until_parked();
}

/// What waits in `id`: each message, with whose it is.
fn waiting(trek: &Trek, cx: &TestAppContext, id: &str) -> Vec<(String, Option<String>)> {
    trek.read(cx, |ws, _| {
        ws.live.get(id).map_or(vec![], |l| {
            l.queued
                .iter()
                .map(|q| (q.text.clone(), q.from.as_ref().map(|f| f.name.clone())))
                .collect()
        })
    })
}

fn theirs(text: &str) -> (String, Option<String>) {
    (text.into(), Some(SENDER.into()))
}

fn mine(text: &str) -> (String, Option<String>) {
    (text.into(), None)
}

/// The messages in `id`'s transcript, in order.
fn said(trek: &Trek, cx: &TestAppContext, id: &str) -> Vec<String> {
    trek.items(cx, id)
        .into_iter()
        .filter_map(|i| match i {
            Item::User { text, .. } => Some(text),
            _ => None,
        })
        .collect()
}

/// Wait until `id`'s agent has been given `text`; the messages it was given with that in them.
async fn heard(trek: &Trek, cx: &mut TestAppContext, id: &str, text: &str) -> Vec<String> {
    let given = |ws: &trek_app::workspace::Workspace, id: &str, text: &str| -> Vec<String> {
        ws.thread(id)
            .and_then(|t| t.native_id.clone())
            .map(|s| trek_agents::mock::remembered(&s))
            .unwrap_or_default()
            .into_iter()
            .filter(|m| m.contains(text))
            .collect()
    };
    let (tid, want) = (id.to_string(), text.to_string());
    trek.wait(cx, "its agent to be given the message", move |ws| {
        !given(ws, &tid, &want).is_empty()
    })
    .await;
    trek.read(cx, |ws, _| given(ws, id, text))
}

fn user_stopped(trek: &Trek, cx: &TestAppContext, id: &str) -> bool {
    trek.read(cx, |ws, _| ws.user_stopped(id))
}

async fn stop(trek: &Trek, cx: &mut TestAppContext, id: &str) {
    trek.update(cx, |ws, cx| ws.interrupt(id, cx));
    trek.wait_done(cx, id, RunState::Idle).await;
}

/// Put the pointer on queue row `ix`; whether its control `name` shows.
fn offers(trek: &Trek, cx: &mut TestAppContext, name: &'static str, ix: usize) -> bool {
    let row: ElementId = ("queue-row", ix).into();
    trek.render(cx);
    trek.window(cx, |window, cx| window.hover(row, cx));
    trek.render(cx);
    trek.visible(cx, (name, ix))
}

// ---------- how it goes ----------

#[test]
fn it_joins_the_running_turn() {
    run(async |cx| {
        let trek = open(cx);
        let (from, id) = long_turn(&trek, cx).await;
        assert_eq!(
            tell(&trek, cx, (&from, &id), "use the new parser", None),
            "joined_turn"
        );
        assert_eq!(waiting(&trek, cx, &id), []);
        let given = heard(&trek, cx, &id, "use the new parser").await;
        assert_eq!(given, ["use the new parser"], "once, as it was sent");
        let tid = id.clone();
        trek.wait(cx, "the turn to take it up", move |ws| {
            ws.turn_running(&tid)
                && ws.live[&tid].items.iter().any(
                    |i| matches!(i, Item::Assistant { text } if text.contains("Noted — use the new parser")),
                )
        })
        .await;
        assert_eq!(
            said(&trek, cx, &id),
            ["mock:long 600s", "use the new parser"]
        );
        // The same as "now", said out loud.
        assert_eq!(
            tell(&trek, cx, (&from, &id), "and its tests", Some("now")),
            "joined_turn"
        );
    });
}

#[test]
fn it_joins_whatever_the_users_own_setting_is() {
    run(async |cx| {
        let trek = open_with(cx, |s| s.general.follow_up = FollowUp::Queue);
        let (from, id) = long_turn(&trek, cx).await;
        assert_eq!(
            tell(&trek, cx, (&from, &id), "use the new parser", None),
            "joined_turn"
        );
        // The user's own still waits, as they set it.
        trek.send(cx, "then the docs");
        assert_eq!(waiting(&trek, cx, &id), [mine("then the docs")]);
    });
}

#[test]
fn an_agent_that_takes_none_mid_turn_gets_it_after() {
    run(async |cx| {
        let trek = open(cx);
        let (from, id) = long_turn(&trek, cx).await;
        let agent = |trek: &Trek, cx: &mut TestAppContext, agent: AgentId| {
            trek.update(cx, |ws, cx| {
                ws.threads.iter_mut().find(|t| t.id == id).unwrap().agent = agent;
                cx.notify();
            });
        };
        agent(&trek, cx, AgentId::Acp("example".into()));
        let sent = try_tell(&trek, cx, (&from, &id), "use the new parser", None).unwrap();
        assert_eq!(sent["delivery"], "waits_for_turn_end");
        assert!(
            sent["note"].as_str().unwrap().contains("stop_first"),
            "it hears of the way to reach it sooner: {sent}"
        );
        assert_eq!(waiting(&trek, cx, &id), [theirs("use the new parser")]);
        assert!(
            !offers(&trek, cx, "queue-send", 0),
            "it can't be sent into this turn"
        );
        agent(&trek, cx, mock());
        end_turn(&trek, cx, &id, vec![]);
        assert_eq!(heard(&trek, cx, &id, "use the new parser").await.len(), 1);
        assert_eq!(waiting(&trek, cx, &id), []);
    });
}

#[test]
fn after_the_turn_means_after_it_and_thread_status_counts_it() {
    run(async |cx| {
        let trek = open(cx);
        let (from, id) = long_turn(&trek, cx).await;
        let status = trek.read(cx, |ws, _| ws.thread_status(&from, &id)).unwrap();
        assert_eq!(status["messages_waiting"], 0, "{status}");
        assert_eq!(
            tell(&trek, cx, (&from, &id), "then the docs", Some("after_turn")),
            "waits_for_turn_end"
        );
        let status = trek.read(cx, |ws, _| ws.thread_status(&from, &id)).unwrap();
        assert_eq!(status["messages_waiting"], 1, "{status}");
        assert_eq!(said(&trek, cx, &id), ["mock:long 600s"]);
        end_turn(&trek, cx, &id, vec![]);
        assert_eq!(heard(&trek, cx, &id, "then the docs").await.len(), 1);
        assert_eq!(said(&trek, cx, &id), ["mock:long 600s", "then the docs"]);
        assert_eq!(waiting(&trek, cx, &id), []);
    });
}

#[test]
fn stop_first_stops_the_turn_then_sends() {
    run(async |cx| {
        let trek = open(cx);
        let (from, id) = long_turn(&trek, cx).await;
        // One that was waiting already goes with it, ahead of it.
        tell(
            &trek,
            cx,
            (&from, &id),
            "Keep the old parser.",
            Some("after_turn"),
        );
        assert_eq!(
            tell(
                &trek,
                cx,
                (&from, &id),
                "Say where it stands.",
                Some("stop_first")
            ),
            "stopped_then_sent"
        );
        let given = heard(&trek, cx, &id, "Say where it stands.").await;
        assert_eq!(given, ["Keep the old parser.\n\nSay where it stands."]);
        trek.wait_done(cx, &id, RunState::Idle).await;
        assert_eq!(said(&trek, cx, &id).len(), 2);
        assert!(!user_stopped(&trek, cx, &id), "the user stopped nothing");
        assert_eq!(waiting(&trek, cx, &id), []);
        assert_eq!(trek.composer_text(cx), "");
    });
}

#[test]
fn stop_first_gets_through_to_an_agent_that_ignores_the_stop() {
    run(async |cx| {
        let trek = open(cx);
        let (from, id) = at_work(&trek, cx, "mock:deaf 600s").await;
        assert_eq!(
            tell(
                &trek,
                cx,
                (&from, &id),
                "Say where it stands.",
                Some("stop_first")
            ),
            "stopped_then_sent"
        );
        // Another meanwhile goes with it.
        assert_eq!(
            tell(&trek, cx, (&from, &id), "And what's left.", None),
            "stopped_then_sent"
        );
        assert_eq!(waiting(&trek, cx, &id).len(), 2);
        cx.executor()
            .advance_clock(STOP_GRACE + Duration::from_secs(1));
        cx.run_until_parked();
        let tid = id.clone();
        trek.wait(cx, "the message's own turn to be done", move |ws| {
            let l = &ws.live[&tid];
            l.turn_started.is_none() && matches!(l.items.last(), Some(Item::TurnEnd { .. }))
        })
        .await;
        assert_eq!(
            said(&trek, cx, &id),
            ["mock:deaf 600s", "Say where it stands.\n\nAnd what's left."]
        );
        assert_eq!(waiting(&trek, cx, &id), []);
    });
}

#[test]
fn a_way_to_send_that_isnt_one_is_refused() {
    run(async |cx| {
        let trek = open(cx);
        let (from, id) = long_turn(&trek, cx).await;
        let err = try_tell(&trek, cx, (&from, &id), "hi there", Some("soon")).unwrap_err();
        assert!(
            ["soon", "now", "after_turn", "stop_first"]
                .iter()
                .all(|w| err.contains(w)),
            "{err}"
        );
        assert_eq!(waiting(&trek, cx, &id), []);
        assert_eq!(said(&trek, cx, &id), ["mock:long 600s"]);
    });
}

#[test]
fn one_with_nothing_in_it_is_refused() {
    run(async |cx| {
        let trek = open(cx);
        let (from, id) = long_turn(&trek, cx).await;
        for when in [None, Some("after_turn")] {
            let err = try_tell(&trek, cx, (&from, &id), " \n", when).unwrap_err();
            assert!(err.contains("needs a prompt"), "{err}");
        }
        assert_eq!(waiting(&trek, cx, &id), []);
        stop(&trek, cx, &id).await;
        try_tell(&trek, cx, (&from, &id), "  ", None).unwrap_err();
        assert!(user_stopped(&trek, cx, &id), "nothing went on");
        assert_eq!(said(&trek, cx, &id), ["mock:long 600s"]);
    });
}

// ---------- in line ----------

#[test]
fn what_agents_sent_goes_as_one_message_and_the_users_one_a_turn() {
    run(async |cx| {
        let trek = open_with(cx, |s| s.general.follow_up = FollowUp::Queue);
        let (from, id) = long_turn(&trek, cx).await;
        trek.send(cx, "first of mine");
        tell(
            &trek,
            cx,
            (&from, &id),
            "Keep the old parser.",
            Some("after_turn"),
        );
        trek.send(cx, "second of mine");
        tell(
            &trek,
            cx,
            (&from, &id),
            "Skip the docs.",
            Some("after_turn"),
        );
        assert_eq!(
            waiting(&trek, cx, &id),
            [
                mine("first of mine"),
                theirs("Keep the old parser."),
                mine("second of mine"),
                theirs("Skip the docs."),
            ]
        );
        for _ in 0..3 {
            end_turn(&trek, cx, &id, vec![]);
        }
        assert_eq!(
            said(&trek, cx, &id),
            [
                "mock:long 600s",
                "first of mine",
                "Keep the old parser.\n\nSkip the docs.",
                "second of mine",
            ]
        );
        assert_eq!(waiting(&trek, cx, &id), []);
    });
}

#[test]
fn a_row_says_whose_it_is_and_sends_it_now() {
    run(async |cx| {
        let trek = open_with(cx, |s| s.general.follow_up = FollowUp::Queue);
        let (from, id) = long_turn(&trek, cx).await;
        tell(
            &trek,
            cx,
            (&from, &id),
            "Skip the docs.",
            Some("after_turn"),
        );
        trek.send(cx, "then open a pull request");
        tell(
            &trek,
            cx,
            (&from, &id),
            "Keep the old parser.",
            Some("after_turn"),
        );
        // Its name then, whatever it's called later.
        name(&trek, cx, &from, "Something else");
        trek.render(cx);
        assert!(trek.visible(cx, ("queue-from", 0usize)));
        assert!(
            !trek.visible(cx, ("queue-from", 1usize)),
            "the user's own says nothing of it"
        );
        assert_eq!(waiting(&trek, cx, &id)[0], theirs("Skip the docs."));
        // An agent's isn't the user's to rewrite; they can send or remove it.
        assert!(!offers(&trek, cx, "queue-edit", 0));
        assert!(trek.visible(cx, ("queue-send", 0usize)));
        assert!(trek.visible(cx, ("queue-remove", 0usize)));
        assert!(offers(&trek, cx, "queue-edit", 1));

        // The user's own, into the running turn, and only that one.
        trek.click(cx, ("queue-send", 1usize));
        assert_eq!(
            heard(&trek, cx, &id, "then open a pull request").await,
            ["then open a pull request"]
        );
        assert_eq!(
            waiting(&trek, cx, &id),
            [theirs("Skip the docs."), theirs("Keep the old parser.")]
        );
        // And an agent's.
        assert!(offers(&trek, cx, "queue-send", 1));
        trek.click(cx, ("queue-send", 1usize));
        assert_eq!(
            heard(&trek, cx, &id, "Keep the old parser.").await,
            ["Keep the old parser."]
        );
        assert_eq!(waiting(&trek, cx, &id), [theirs("Skip the docs.")]);
        assert!(trek.read(cx, |ws, _| ws.turn_running(&id)));
    });
}

// ---------- the user's Stop, a failure, a question ----------

#[test]
fn the_users_stop_holds_what_agents_sent_until_the_user_goes_on() {
    run(async |cx| {
        let trek = open_with(cx, |s| s.general.follow_up = FollowUp::Queue);
        let (from, id) = long_turn(&trek, cx).await;
        tell(
            &trek,
            cx,
            (&from, &id),
            "Skip the docs.",
            Some("after_turn"),
        );
        trek.send(cx, "then open a pull request");
        stop(&trek, cx, &id).await;
        // The user's own comes back to them, as ever; the agent's stays a row.
        assert_eq!(trek.composer_text(cx), "then open a pull request");
        assert_eq!(waiting(&trek, cx, &id), [theirs("Skip the docs.")]);
        assert!(user_stopped(&trek, cx, &id));
        let status = trek.read(cx, |ws, _| ws.thread_status(&from, &id)).unwrap();
        assert_eq!(status["messages_waiting"], 1, "{status}");
        assert_eq!(status["stopped_by_user"], true, "{status}");
        assert_eq!(status["status"], "finished", "{status}");
        // `list_threads` says the same of it.
        let list = trek
            .read(cx, |ws, _| ws.list_threads(&from, &serde_json::json!({})))
            .unwrap();
        assert_eq!(list["threads"][0]["status"], "finished", "{list}");
        assert_eq!(list["threads"][0]["messages_waiting"], 1, "{list}");
        assert_eq!(list["counts"]["finished"], 1, "{list}");
        // A turn the agent takes by itself (a watcher's news) doesn't let it go.
        trek.update(cx, |ws, cx| {
            let news = AgentEvent::TextDelta("The watcher says the build broke.".into());
            ws.apply_events(&id, vec![news], cx)
        });
        end_turn(&trek, cx, &id, vec![]);
        cx.executor().advance_clock(Duration::from_secs(60));
        cx.run_until_parked();
        assert!(!trek.read(cx, |ws, _| ws.turn_running(&id)));
        assert_eq!(waiting(&trek, cx, &id), [theirs("Skip the docs.")]);

        // The user goes on: it goes along, said to be whose it is, and theirs counts first.
        trek.press(cx, "enter");
        let given = heard(&trek, cx, &id, "then open a pull request").await;
        assert_eq!(given.len(), 1, "one message: {given:?}");
        let (earlier, last) = (
            given[0].find("Skip the docs.").expect("the agent's"),
            given[0].find("then open a pull request").unwrap(),
        );
        assert!(earlier < last && given[0].contains(SENDER), "{given:?}");
        trek.wait_done(cx, &id, RunState::Idle).await;
        assert_eq!(
            said(&trek, cx, &id),
            [
                "mock:long 600s",
                "then open a pull request",
                "Skip the docs."
            ],
            "both as they were written"
        );
        assert_eq!(waiting(&trek, cx, &id), []);
        assert!(!user_stopped(&trek, cx, &id));
    });
}

/// The turn ended well as the user pressed Stop, before its agent heard of it: nothing queued
/// starts by itself, the user's own included, which would let the agent's go after it.
#[test]
fn a_stop_holds_though_the_turn_had_just_ended_well() {
    run(async |cx| {
        let trek = open_with(cx, |s| s.general.follow_up = FollowUp::Queue);
        let (from, id) = long_turn(&trek, cx).await;
        trek.send(cx, "then open a pull request");
        tell(
            &trek,
            cx,
            (&from, &id),
            "Skip the docs.",
            Some("after_turn"),
        );
        trek.update(cx, |ws, cx| {
            ws.interrupt(&id, cx);
            ws.apply_events(&id, vec![AgentEvent::TurnComplete { error: None }], cx);
        });
        cx.run_until_parked();
        assert!(!trek.read(cx, |ws, _| ws.turn_running(&id)));
        assert_eq!(said(&trek, cx, &id), ["mock:long 600s"], "nothing went");
        assert_eq!(trek.composer_text(cx), "then open a pull request");
        assert_eq!(waiting(&trek, cx, &id), [theirs("Skip the docs.")]);
        assert!(user_stopped(&trek, cx, &id));
    });
}

/// With the thread's folder gone, the user's message fails, and what an agent sent isn't lost
/// with it.
#[test]
fn with_its_folder_gone_it_stays_in_line() {
    run(async |cx| {
        let trek = open(cx);
        let (from, id) = long_turn(&trek, cx).await;
        tell(
            &trek,
            cx,
            (&from, &id),
            "Skip the docs.",
            Some("after_turn"),
        );
        stop(&trek, cx, &id).await;
        let gone = std::env::temp_dir().join(format!("trek-gone-{id}"));
        trek.update(cx, |ws, cx| {
            ws.store
                .update_thread(&id, |t| t.cwd = Some(gone.clone()))
                .expect("a folder that isn't there");
            ws.reload(cx);
        });
        trek.send(cx, "carry on");
        trek.wait_done(cx, &id, RunState::Failed).await;
        assert_eq!(said(&trek, cx, &id), ["mock:long 600s", "carry on"]);
        assert_eq!(waiting(&trek, cx, &id), [theirs("Skip the docs.")]);
    });
}

#[test]
fn a_row_left_after_a_stop_can_be_sent_or_removed() {
    run(async |cx| {
        let trek = open(cx);
        let gone = Rc::new(RefCell::new(None));
        let sink = gone.clone();
        cx.update(|cx| {
            cx.subscribe(&trek.ws, move |_, e: &WorkspaceEvent, _| {
                if let WorkspaceEvent::Toast {
                    undo: Some(undo @ UndoAction::Requeue { .. }),
                    ..
                } = e
                {
                    *sink.borrow_mut() = Some(undo.clone());
                }
            })
            .detach()
        });
        let (from, id) = long_turn(&trek, cx).await;
        tell(
            &trek,
            cx,
            (&from, &id),
            "Skip the docs.",
            Some("after_turn"),
        );
        stop(&trek, cx, &id).await;
        assert!(offers(&trek, cx, "queue-remove", 0));
        trek.click(cx, ("queue-remove", 0usize));
        assert_eq!(waiting(&trek, cx, &id), []);
        // Taken back, it's a row again, not a draft.
        let undo = gone.borrow_mut().take().expect("a way back");
        trek.update(cx, |ws, cx| ws.undo(undo, cx));
        cx.run_until_parked();
        assert_eq!(waiting(&trek, cx, &id), [theirs("Skip the docs.")]);
        assert_eq!(trek.composer_text(cx), "");
        assert!(offers(&trek, cx, "queue-send", 0));
        trek.click(cx, ("queue-send", 0usize));
        assert_eq!(
            heard(&trek, cx, &id, "Skip the docs.").await,
            ["Skip the docs."]
        );
        assert_eq!(waiting(&trek, cx, &id), []);
    });
}

#[test]
fn the_users_stop_beats_an_agents() {
    run(async |cx| {
        let trek = open(cx);
        // The agent stops the turn for its message, and the user stops it too before it's done.
        let (from, id) = at_work(&trek, cx, "mock:deaf 600s").await;
        tell(
            &trek,
            cx,
            (&from, &id),
            "Say where it stands.",
            Some("stop_first"),
        );
        trek.update(cx, |ws, cx| ws.interrupt(&id, cx));
        // One that comes after the user's Stop waits for them too, however it's sent.
        for when in [None, Some("after_turn"), Some("stop_first")] {
            assert_eq!(
                tell(&trek, cx, (&from, &id), "Then the docs.", when),
                "waits_for_user"
            );
        }
        cx.executor()
            .advance_clock(STOP_GRACE + Duration::from_secs(1));
        trek.wait_done(cx, &id, RunState::Idle).await;
        cx.run_until_parked();
        assert!(!trek.read(cx, |ws, _| ws.turn_running(&id)));
        assert!(user_stopped(&trek, cx, &id));
        assert_eq!(said(&trek, cx, &id), ["mock:deaf 600s"], "nothing went");
        assert_eq!(waiting(&trek, cx, &id).len(), 4);
        assert_eq!(trek.composer_text(cx), "");
    });
}

#[test]
fn a_new_message_to_a_stopped_thread_starts_a_turn_and_says_the_user_stopped_it() {
    run(async |cx| {
        let trek = open(cx);
        let (from, id) = long_turn(&trek, cx).await;
        tell(
            &trek,
            cx,
            (&from, &id),
            "Skip the docs.",
            Some("after_turn"),
        );
        stop(&trek, cx, &id).await;
        let sent = try_tell(&trek, cx, (&from, &id), "Say where it stands.", None).unwrap();
        assert_eq!(sent["delivery"], "started_turn");
        assert!(sent["note"].as_str().unwrap().contains("user had stopped"));
        assert_eq!(
            heard(&trek, cx, &id, "Say where it stands.").await,
            ["Skip the docs.\n\nSay where it stands."],
            "with what waited, as one"
        );
        assert_eq!(waiting(&trek, cx, &id), []);
    });
}

#[test]
fn a_turn_that_fails_leaves_it_in_line() {
    run(async |cx| {
        let trek = open_with(cx, |s| s.general.follow_up = FollowUp::Queue);
        let (from, id) = long_turn(&trek, cx).await;
        tell(
            &trek,
            cx,
            (&from, &id),
            "Skip the docs.",
            Some("after_turn"),
        );
        trek.send(cx, "then open a pull request");
        fail_turn(&trek, cx, &id);
        assert_eq!(trek.run_state(cx, &id), RunState::Failed);
        assert_eq!(trek.composer_text(cx), "then open a pull request");
        assert_eq!(waiting(&trek, cx, &id), [theirs("Skip the docs.")]);
        // A turn the agent takes by itself isn't the user going on.
        trek.update(cx, |ws, cx| {
            let news = AgentEvent::TextDelta("The watcher says the build broke.".into());
            ws.apply_events(&id, vec![news], cx)
        });
        end_turn(&trek, cx, &id, vec![]);
        assert_eq!(waiting(&trek, cx, &id), [theirs("Skip the docs.")]);
        trek.press(cx, "enter");
        let given = heard(&trek, cx, &id, "Skip the docs.").await;
        assert!(
            given.len() == 1 && given[0].contains("then open a pull request"),
            "{given:?}"
        );
        assert_eq!(waiting(&trek, cx, &id), []);
    });
}

#[test]
fn nothing_goes_while_the_user_is_asked_something() {
    run(async |cx| {
        let trek = open(cx);
        let (from, id) = long_turn(&trek, cx).await;
        tell(
            &trek,
            cx,
            (&from, &id),
            "Skip the docs.",
            Some("after_turn"),
        );
        // A plan offered once the turn is over, as Codex does.
        let plan = AgentEvent::PermissionRequest {
            request_id: "plan-1".into(),
            title: "Plan".into(),
            detail: String::new(),
            prompt: Some(Prompt::Plan("1. Add the route\n2. Test it".into())),
            call: None,
        };
        end_turn(&trek, cx, &id, vec![plan]);
        assert_eq!(trek.run_state(cx, &id), RunState::NeedsYou);
        assert_eq!(waiting(&trek, cx, &id), [theirs("Skip the docs.")]);
        // Not from its row, and no other may be sent.
        assert!(!offers(&trek, cx, "queue-send", 0));
        assert!(
            trek.update(cx, |ws, cx| ws.queue_send_now(&id, 0, cx))
                .is_err()
        );
        for when in [None, Some("after_turn"), Some("stop_first")] {
            let err = try_tell(&trek, cx, (&from, &id), "Go ahead, yes.", when).unwrap_err();
            assert!(err.contains("only they can answer"), "{err}");
        }
        assert_eq!(said(&trek, cx, &id), ["mock:long 600s"]);
        // Answered, it's still the user's thread to go on with.
        trek.update(cx, |ws, cx| ws.respond(&id, "plan-1", Decision::Deny, cx));
        cx.run_until_parked();
        assert_eq!(waiting(&trek, cx, &id), [theirs("Skip the docs.")]);
        assert_eq!(trek.composer_text(cx), "");
        assert!(offers(&trek, cx, "queue-send", 0));
    });
}

// ---------- a usage limit ----------

/// Run Trek's usage-limit clock on the test clock: wall time moves as the executor's does.
fn test_clock(trek: &Trek, cx: &mut TestAppContext) {
    let exec = cx.executor();
    let (start, base) = (exec.now(), now_ms());
    trek.update(cx, move |ws, _| {
        ws.clock = Clock::new(move || base + (exec.now() - start).as_millis() as i64)
    });
}

#[test]
fn at_a_usage_limit_it_waits_for_the_reset_and_called_off_it_stays_a_row() {
    run(async |cx| {
        let trek = open(cx);
        test_clock(&trek, cx);
        let (from, id) = long_turn(&trek, cx).await;
        stop(&trek, cx, &id).await;
        trek.send(cx, "mock:limit 5s");
        let tid = id.clone();
        trek.wait(cx, "the limit to pause it", move |ws| {
            ws.pause(&tid).is_some() && !ws.turn_running(&tid)
        })
        .await;
        assert_eq!(
            tell(&trek, cx, (&from, &id), "Skip the docs.", None),
            "waits_for_limit_reset"
        );
        trek.send(cx, "then open a pull request");
        trek.render(cx);
        assert!(trek.visible(cx, ("limit-queued-from", 0usize)));
        assert!(!trek.visible(cx, ("limit-queued-from", 1usize)));
        let status = trek.read(cx, |ws, _| ws.thread_status(&from, &id)).unwrap();
        assert_eq!(status["messages_waiting"], 2, "{status}");
        // Called off: the user's goes back to them, the agent's waits above.
        trek.update(cx, |ws, cx| ws.cancel_resume(&id, cx));
        cx.run_until_parked();
        assert_eq!(trek.composer_text(cx), "then open a pull request");
        assert_eq!(waiting(&trek, cx, &id), [theirs("Skip the docs.")]);

        // Sent again, it goes at the reset.
        assert_eq!(
            tell(&trek, cx, (&from, &id), "Say where it stands.", None),
            "waits_for_limit_reset"
        );
        let session = trek
            .read(cx, |ws, _| ws.thread(&id).and_then(|t| t.native_id.clone()))
            .unwrap();
        trek_agents::mock::lift_limit(&session);
        let wait = trek.read(cx, |ws, _| {
            ws.pause(&id).unwrap().resets_at.unwrap() - ws.now() + RESUME_GRACE_MS
        });
        for _ in 0..(wait as u64 / 1000 + 30).div_ceil(5) {
            cx.executor().advance_clock(Duration::from_secs(5));
            cx.run_until_parked();
        }
        assert_eq!(heard(&trek, cx, &id, "Say where it stands.").await.len(), 1);
    });
}

// ---------- a restart ----------

/// The folder a run's database goes in, and the project its threads are in.
struct Run {
    db: std::path::PathBuf,
    project: std::path::PathBuf,
}

impl Run {
    fn new(name: &str) -> Self {
        Run {
            db: new_project(name).join("trek.sqlite"),
            project: new_project("project"),
        }
    }

    fn store(&self) -> Store {
        Store::open(&self.db).expect("store")
    }

    fn launch(&self, cx: &mut TestAppContext, tweak: impl FnOnce(&mut Settings)) -> Trek {
        let mut s = settings();
        s.user_projects.push(self.project.display().to_string());
        tweak(&mut s);
        let (ws, root, window) = launch(cx, self.store(), s);
        let trek = Trek {
            ws,
            root,
            window,
            project: self.project.clone(),
        };
        trek.render(cx);
        trek
    }

    /// Launch again after `trek` went without a word (a crash: nothing more is saved), on `id`.
    fn relaunch(&self, cx: &mut TestAppContext, trek: Trek, id: &str) -> Trek {
        trek.window(cx, |window, _| window.remove_window());
        let again = self.launch(cx, |_| {});
        show(&again, cx, id);
        again
    }
}

fn show(trek: &Trek, cx: &mut TestAppContext, id: &str) {
    trek.update(cx, |ws, cx| ws.navigate(Route::Thread(id.to_string()), cx));
    trek.render(cx);
    cx.run_until_parked();
}

#[test]
fn after_a_restart_it_waits_as_it_was_and_goes_with_the_resumed_turn() {
    run(async |cx| {
        let run_ = Run::new("agents-resume");
        let trek = run_.launch(cx, |_| {});
        let (from, id) = long_turn(&trek, cx).await;
        tell(
            &trek,
            cx,
            (&from, &id),
            "Skip the docs.",
            Some("after_turn"),
        );
        let again = run_.relaunch(cx, trek, &id);
        assert_eq!(waiting(&again, cx, &id), [theirs("Skip the docs.")]);
        assert_eq!(again.composer_text(cx), "", "never a draft");
        assert!(
            !again.read(cx, |ws, _| ws.turn_running(&id)),
            "nor by itself"
        );
        assert!(!user_stopped(&again, cx, &id));
        again.update(cx, |ws, cx| ws.resume_interrupted(&id, cx));
        let given = heard(&again, cx, &id, "Skip the docs.").await;
        let word = again.read(cx, |ws, _| ws.resume_message());
        assert!(
            given.len() == 1 && given[0].starts_with(&word),
            "with Trek's word to go on: {given:?}"
        );
        assert_eq!(waiting(&again, cx, &id), []);
        again.wait_done(cx, &id, RunState::Idle).await;
        // Gone for good: the next launch doesn't send it twice.
        let third = run_.relaunch(cx, again, &id);
        assert_eq!(waiting(&third, cx, &id), []);
        assert_eq!(
            (said(&third, cx, &id).iter())
                .filter(|m| m.contains("Skip the docs."))
                .count(),
            1
        );
    });
}

#[test]
fn after_a_restart_the_users_stop_still_holds() {
    run(async |cx| {
        let run_ = Run::new("agents-stopped");
        let trek = run_.launch(cx, |_| {});
        let (from, id) = long_turn(&trek, cx).await;
        tell(
            &trek,
            cx,
            (&from, &id),
            "Skip the docs.",
            Some("after_turn"),
        );
        stop(&trek, cx, &id).await;
        let again = run_.relaunch(cx, trek, &id);
        assert_eq!(waiting(&again, cx, &id), [theirs("Skip the docs.")]);
        assert!(user_stopped(&again, cx, &id));
        assert_eq!(again.composer_text(cx), "");
        assert!(!again.read(cx, |ws, _| ws.turn_running(&id)));
        // The user's next message takes it along.
        again.send(cx, "carry on with the tests");
        let given = heard(&again, cx, &id, "Skip the docs.").await;
        assert!(
            given.len() == 1 && given[0].contains("carry on with the tests"),
            "{given:?}"
        );
        assert_eq!(waiting(&again, cx, &id), []);
    });
}

/// With nothing waiting, whoever sends next is still told the user had stopped it; not once the
/// user has gone on.
#[test]
fn after_a_restart_the_sender_still_hears_of_the_users_stop() {
    run(async |cx| {
        let run_ = Run::new("agents-stopped-empty");
        let trek = run_.launch(cx, |_| {});
        let (from, id) = long_turn(&trek, cx).await;
        stop(&trek, cx, &id).await;
        let again = run_.relaunch(cx, trek, &id);
        assert!(user_stopped(&again, cx, &id));
        let sent = try_tell(&again, cx, (&from, &id), "Say where it stands.", None).unwrap();
        assert_eq!(sent["delivery"], "started_turn");
        assert!(sent["note"].as_str().unwrap().contains("user had stopped"));
        again.wait_done(cx, &id, RunState::Idle).await;
        let third = run_.relaunch(cx, again, &id);
        assert!(!user_stopped(&third, cx, &id));
    });
}

// ---------- from a thread that didn't start this one ----------

fn set_reach(trek: &Trek, cx: &mut TestAppContext, others: OtherThreads) {
    trek.update(cx, |ws, _| ws.settings.permissions.other_threads = others);
}

fn set_level(trek: &Trek, cx: &mut TestAppContext, id: &str, level: HandHolding) {
    trek.update(cx, |ws, cx| {
        ws.store
            .update_thread(id, |t| t.hand_holding = level)
            .expect("its level");
        ws.reload(cx);
    });
}

fn set_plan(trek: &Trek, cx: &mut TestAppContext, id: &str, plan: bool) {
    trek.update(cx, |ws, _| {
        ws.live.entry(id.to_string()).or_default().plan = plan
    });
}

/// What waits in `id`, without the line that says whose it is.
fn waiting_words(trek: &Trek, cx: &TestAppContext, id: &str) -> Vec<String> {
    trek.read(cx, |ws, _| {
        let queued = ws.live.get(id).map(|l| l.queued.iter());
        queued
            .into_iter()
            .flatten()
            .map(|q| q.words().to_string())
            .collect()
    })
}

fn running(trek: &Trek, cx: &TestAppContext, id: &str) -> bool {
    trek.read(cx, |ws, _| ws.turn_running(id))
}

/// A thread at work on the user's prompt, on screen, and one that may write there without having
/// started it.
async fn peers(trek: &Trek, cx: &mut TestAppContext) -> (String, String) {
    set_reach(trek, cx, OtherThreads::Project);
    let from = trek.quiet_thread(cx);
    name(trek, cx, &from, SENDER);
    let id = trek.quiet_thread(cx);
    trek.send(cx, "mock:long 600s");
    let tid = id.clone();
    trek.wait(cx, "its turn", move |ws| ws.turn_running(&tid))
        .await;
    (from, id)
}

/// A message waits for the turn's end, and what its sender may do there is looked at again then:
/// where it may no longer write, it's a row the user sends or removes.
#[test]
fn what_waited_goes_only_where_its_sender_may_still_write() {
    type Change = fn(&Trek, &mut TestAppContext, &str, &str);
    let changes: [(&str, Change, Change); 4] = [
        (
            "more access there",
            |t, cx, _, id| set_level(t, cx, id, HandHolding::FullAccess),
            |t, cx, _, id| set_level(t, cx, id, HandHolding::Auto),
        ),
        (
            "less access here",
            |t, cx, from, _| set_level(t, cx, from, HandHolding::Supervised),
            |t, cx, from, _| set_level(t, cx, from, HandHolding::Auto),
        ),
        (
            "the plan approved",
            |t, cx, _, id| set_plan(t, cx, id, false),
            |t, cx, _, id| set_plan(t, cx, id, true),
        ),
        (
            "the setting off",
            |t, cx, _, _| set_reach(t, cx, OtherThreads::Off),
            |t, cx, _, _| set_reach(t, cx, OtherThreads::Project),
        ),
    ];
    run(async |cx| {
        let trek = open(cx);
        for (what, change, back) in changes {
            let (from, id) = peers(&trek, cx).await;
            let planned = what == "the plan approved";
            for t in [&from, &id] {
                set_plan(&trek, cx, t, planned);
            }
            let how = tell(
                &trek,
                cx,
                (&from, &id),
                "Skip the docs.",
                Some("after_turn"),
            );
            assert_eq!(how, "waits_for_turn_end");
            // It was planning as it wrote that.
            set_plan(&trek, cx, &from, false);
            change(&trek, cx, &from, &id);
            end_turn(&trek, cx, &id, vec![]);
            assert!(!running(&trek, cx, &id), "{what}");
            assert_eq!(waiting_words(&trek, cx, &id), ["Skip the docs."], "{what}");
            // Nor along with the user's next message, after which it still waits.
            trek.update(cx, |ws, cx| {
                ws.send_to(&id, "explain the startup".into(), vec![], cx)
            });
            end_turn(&trek, cx, &id, vec![]);
            assert!(!running(&trek, cx, &id), "{what}");
            assert!(
                !said(&trek, cx, &id)
                    .iter()
                    .any(|m| m.contains("Skip the docs."))
            );
            assert_eq!(waiting_words(&trek, cx, &id), ["Skip the docs."], "{what}");
            // As things were again, it goes after the next turn.
            back(&trek, cx, &from, &id);
            trek.update(cx, |ws, cx| {
                ws.send_to(&id, "mock:long 600s".into(), vec![], cx)
            });
            end_turn(&trek, cx, &id, vec![]);
            heard(&trek, cx, &id, "Skip the docs.").await;
            assert!(waiting_words(&trek, cx, &id).is_empty(), "{what}");
        }
    });
}

/// The rest of the queue doesn't wait for one that's held, and the user's Send is their word on it:
/// it goes, its sender hears the answer, and the chat says whose it was.
#[test]
fn one_that_is_held_goes_when_the_user_sends_it() {
    run(async |cx| {
        let trek = open(cx);
        let (from, id) = peers(&trek, cx).await;
        tell(
            &trek,
            cx,
            (&from, &id),
            "Skip the docs.",
            Some("after_turn"),
        );
        set_level(&trek, cx, &id, HandHolding::FullAccess);
        trek.update(cx, |ws, _| {
            let mine = trek_core::queue::Queued::new("explain the startup", vec![]);
            ws.live.get_mut(&id).unwrap().queued.push(mine);
        });
        for _ in 0..2 {
            end_turn(&trek, cx, &id, vec![]);
        }
        assert!(!running(&trek, cx, &id));
        assert!(said(&trek, cx, &id).contains(&"explain the startup".to_string()));
        assert_eq!(waiting_words(&trek, cx, &id), ["Skip the docs."]);

        assert!(offers(&trek, cx, "queue-send", 0));
        trek.click(cx, ("queue-send", 0usize));
        heard(&trek, cx, &id, "Skip the docs.").await;
        assert!(waiting_words(&trek, cx, &id).is_empty());
        end_turn(&trek, cx, &id, vec![]);
        let waits = from.clone();
        trek.wait(cx, "its sender to hear", move |ws| {
            let items = ws.live.get(&waits).map(|l| l.items.to_vec());
            items.is_some_and(|all| {
                all.iter().any(|i| matches!(i, Item::User { text, .. } if trek_core::orchestrate::is_thread_wake(text)))
            })
        })
        .await;
        trek.render(cx);
        let ix = trek
            .items(cx, &id)
            .iter()
            .position(
                |i| matches!(i, Item::User { text, .. } if trek_core::queue::is_from_peer(text)),
            )
            .expect("in the chat");
        assert!(trek.visible(cx, ("message-from", ix)));
        assert!(
            !trek.visible(cx, ("message-from", 0usize)),
            "the user's own"
        );
        // Taken back, it's words for the user to send as theirs.
        end_turn(&trek, cx, &id, vec![]);
        let back = trek.update(cx, |ws, cx| {
            let item = ws.live[&id].items.id_at(ix).unwrap().to_string();
            ws.rewind(&id, &item, false, cx)
        });
        assert_eq!(back.expect("taken back").0, "Skip the docs.");
    });
}

/// `id`, paused at a usage limit, with a message waiting there whose sender may no longer write as
/// the limit resets. `asked`: the user asked for the thread to go on then.
async fn held_at_the_reset(cx: &mut TestAppContext, asked: bool) -> (Trek, String) {
    let trek = open_with(cx, |s| s.general.on_usage_limit = OnUsageLimit::Ask);
    test_clock(&trek, cx);
    set_reach(&trek, cx, OtherThreads::Project);
    let from = trek.quiet_thread(cx);
    let id = trek.quiet_thread(cx);
    trek.send(cx, "mock:limit 5s");
    let tid = id.clone();
    trek.wait(cx, "the limit to pause it", move |ws| {
        ws.pause(&tid).is_some() && !ws.turn_running(&tid)
    })
    .await;
    let how = tell(&trek, cx, (&from, &id), "Skip the docs.", None);
    assert_eq!(how, "waits_for_limit_reset");
    if asked {
        trek.update(cx, |ws, cx| ws.resume_at_reset(&id, cx));
    }
    set_level(&trek, cx, &id, HandHolding::FullAccess);
    let session = trek
        .read(cx, |ws, _| ws.thread(&id).and_then(|t| t.native_id.clone()))
        .unwrap();
    trek_agents::mock::lift_limit(&session);
    for _ in 0..60 {
        cx.executor().advance_clock(Duration::from_secs(5));
        cx.run_until_parked();
    }
    trek.read(cx, |ws, _| {
        assert!(ws.pause(&id).is_none());
        assert!(ws.store.awaited_replies().unwrap().is_empty());
    });
    assert_eq!(waiting_words(&trek, cx, &id), ["Skip the docs."]);
    (trek, id)
}

/// The same for one that waited out a usage limit. The user hadn't asked the thread to go on by
/// itself, so with that message held it doesn't.
#[test]
fn what_waited_for_a_limits_reset_is_looked_at_again_too() {
    run(async |cx| {
        let (trek, id) = held_at_the_reset(cx, false).await;
        assert!(!running(&trek, cx, &id));
        assert_eq!(said(&trek, cx, &id), ["mock:limit 5s"]);
    });
}

#[test]
fn a_resume_the_user_asked_for_goes_on_without_what_is_held() {
    run(async |cx| {
        let (trek, id) = held_at_the_reset(cx, true).await;
        heard(&trek, cx, &id, trek_core::limit::CONTINUE).await;
    });
}

/// A later message that never went, held or left as a row, leaves its sender waiting for the answer
/// to the one before, which the thread's agent did get.
#[test]
fn one_that_is_held_leaves_its_sender_waiting_for_the_answer_before() {
    run(async |cx| {
        for called_off in [false, true] {
            let trek = open_with(cx, |s| s.general.on_usage_limit = OnUsageLimit::Ask);
            test_clock(&trek, cx);
            set_reach(&trek, cx, OtherThreads::Project);
            let from = trek.quiet_thread(cx);
            let id = trek.quiet_thread(cx);
            let how = tell(&trek, cx, (&from, &id), "mock:limit 5s", None);
            assert_eq!(how, "started_turn");
            let tid = id.clone();
            trek.wait(cx, "the limit to pause it", move |ws| {
                ws.pause(&tid).is_some() && !ws.turn_running(&tid)
            })
            .await;
            let how = tell(&trek, cx, (&from, &id), "Skip the docs.", None);
            assert_eq!(how, "waits_for_limit_reset");
            if called_off {
                trek.update(cx, |ws, cx| ws.end_pause(&id, false, cx));
                cx.run_until_parked();
            } else {
                set_level(&trek, cx, &id, HandHolding::FullAccess);
                for _ in 0..60 {
                    cx.executor().advance_clock(Duration::from_secs(5));
                    cx.run_until_parked();
                }
            }
            assert_eq!(waiting_words(&trek, cx, &id), ["Skip the docs."]);
            let awaited = trek.read(cx, |ws, _| ws.store.awaited_replies().unwrap());
            assert_eq!(awaited, [(id.clone(), from.clone())], "{called_off}");
        }
    });
}

/// A thread another computer's agent started keeps to that computer's rules: it writes only where
/// they hold too.
#[test]
fn a_thread_with_another_computers_rules_writes_only_where_they_hold() {
    run(async |cx| {
        let run_ = Run::new("agents-rules");
        let store = run_.store();
        let thread = |f: &dyn Fn(&mut trek_core::store::Thread)| {
            let made = store.create_thread(
                Some(&run_.project),
                mock(),
                None,
                Effort::Medium,
                HandHolding::Auto,
            );
            let mut t = made.expect("thread");
            f(&mut t);
            store.save_thread(&t).expect("save");
            t.id
        };
        let rule = PermissionRule::new(RuleKind::Command, "rm", RuleAction::Deny);
        let start = json!({ "depth": 1, "rules": [rule] }).to_string();
        let (from, plain, bound) = (thread(&|_| {}), thread(&|_| {}), thread(&|_| {}));
        for id in [&from, &bound] {
            store.set_machine_start(id, Some(&start)).unwrap();
        }
        let kid = thread(&|t| t.started_by = Some(bound.clone()));
        drop(store);
        let trek = run_.launch(cx, |s| s.permissions.other_threads = OtherThreads::Project);
        let why = try_tell(&trek, cx, (&from, &plain), "hi", None).unwrap_err();
        assert!(why.contains("another computer's rules"), "{why}");
        for to in [&bound, &kid] {
            try_tell(&trek, cx, (&from, to), "explain the startup", None).expect("they hold there");
        }
        try_tell(&trek, cx, (&plain, &bound), "explain the startup", None).expect("fewer rules");
    });
}

/// How many messages an agent may send is counted from the user's last word there, whatever
/// restarts come between.
#[test]
fn after_a_restart_what_an_agent_sent_still_counts() {
    run(async |cx| {
        let run_ = Run::new("agents-count");
        let trek = run_.launch(cx, |_| {});
        let (from, id) = peers(&trek, cx).await;
        for _ in 0..MAX_PER_REQUEST {
            tell(&trek, cx, (&from, &id), "more", Some("after_turn"));
        }
        let again = run_.relaunch(cx, trek, &from);
        set_reach(&again, cx, OtherThreads::Project);
        let why = try_tell(&again, cx, (&from, &id), "more", None).unwrap_err();
        assert!(why.contains("since the user's last message"), "{why}");
        again.send(cx, "explain the startup");
        again.wait_done(cx, &from, RunState::Idle).await;
        let third = run_.relaunch(cx, again, &from);
        set_reach(&third, cx, OtherThreads::Project);
        try_tell(&third, cx, (&from, &id), "more", None).expect("the user has written since");
    });
}

// ---------- the drafts older versions left ----------

const STOP_IT: &str = "Stop the benchmark run and leave what it wrote.";
const DOCS: &str = "When the tests pass, also update the docs.";

/// A database as 0.4.81 left it: a thread in `state`, started by another thread's agent, which had
/// sent it `sent`; `draft` is in its message box.
fn left_behind(run_: &Run, state: RunState, sent: &[&str], draft: &str) -> String {
    let store = run_.store();
    let thread = |title: &str| {
        let mut t = store
            .create_thread(
                Some(&run_.project),
                mock(),
                None,
                Effort::Medium,
                HandHolding::Auto,
            )
            .expect("thread");
        t.title = title.into();
        t
    };
    let starter = thread(SENDER);
    store.save_thread(&starter).expect("save");
    let mut t = thread("Build it");
    t.started_by = Some(starter.id.clone());
    t.run_state = state;
    store.save_thread(&t).expect("save");
    store_items(
        &store,
        &t.id,
        vec![Item::User {
            text: "build it".into(),
            images: vec![],
            at: Some(1),
            resume: None,
            aside: false,
        }],
    );
    let calls = (sent.iter().enumerate())
        .map(|(n, text)| Item::Tool {
            id: format!("call-{n}"),
            title: "mcp__trek-orchestrate__send_to_thread".into(),
            detail: json!({ "id": t.id, "prompt": text }).to_string(),
            output: String::new(),
            status: ToolStatus::Done,
        })
        .collect();
    store_items(&store, &starter.id, calls);
    leave(&store, &t.id, draft);
    t.id
}

fn leave(store: &Store, id: &str, draft: &str) {
    let m = Unsent {
        key: format!("thread:{id}"),
        text: draft.into(),
        images: vec![],
    };
    store.save_unsent_messages([&m]).expect("a draft");
}

#[test]
fn an_old_draft_an_agent_wrote_goes_from_a_finished_thread() {
    run(async |cx| {
        for draft in [STOP_IT.to_string(), format!("{STOP_IT}\n\n{DOCS}")] {
            let run_ = Run::new("old-draft");
            let id = left_behind(&run_, RunState::Idle, &[STOP_IT, DOCS], &draft);
            let trek = run_.launch(cx, |_| {});
            show(&trek, cx, &id);
            assert_eq!(trek.composer_text(cx), "", "{draft}");
            assert_eq!(waiting(&trek, cx, &id), []);
            assert!(!trek.read(cx, |ws, _| ws.turn_running(&id)));
            // And from what's kept.
            trek.update(cx, |ws, _| ws.save_unsent());
            assert_eq!(run_.store().unsent_messages().unwrap(), []);
            trek.window(cx, |window, _| window.remove_window());
        }
    });
}

#[test]
fn an_old_draft_goes_back_in_line_in_a_thread_that_was_cut_off() {
    run(async |cx| {
        let run_ = Run::new("old-draft-working");
        let draft = format!("{DOCS}\n\n{STOP_IT}");
        let id = left_behind(&run_, RunState::Working, &[STOP_IT, DOCS], &draft);
        let trek = run_.launch(cx, |_| {});
        show(&trek, cx, &id);
        assert_eq!(trek.composer_text(cx), "");
        assert_eq!(waiting(&trek, cx, &id), [theirs(DOCS), theirs(STOP_IT)]);
        assert!(!trek.read(cx, |ws, _| ws.turn_running(&id)));
    });
}

#[test]
fn the_users_own_words_in_an_old_draft_stay() {
    run(async |cx| {
        // Between two of an agent's, and a draft that only looks like one of its messages.
        let between = format!("{STOP_IT}\n\nAsk me before you push.\n\n{DOCS}");
        let similar = format!("{STOP_IT} Then tell me how big it got.");
        for (draft, left) in [
            (between.as_str(), "Ask me before you push."),
            (similar.as_str(), similar.as_str()),
        ] {
            let run_ = Run::new("old-draft-mixed");
            let id = left_behind(&run_, RunState::Idle, &[STOP_IT, DOCS], draft);
            let trek = run_.launch(cx, |_| {});
            show(&trek, cx, &id);
            assert_eq!(trek.composer_text(cx), left);
            assert_eq!(waiting(&trek, cx, &id), []);
            trek.window(cx, |window, _| window.remove_window());
        }
    });
}

#[test]
fn old_drafts_are_looked_through_once() {
    run(async |cx| {
        let run_ = Run::new("old-draft-once");
        let id = left_behind(&run_, RunState::Idle, &[STOP_IT], STOP_IT);
        let trek = run_.launch(cx, |_| {});
        cx.run_until_parked();
        trek.window(cx, |window, _| window.remove_window());
        // The user pastes the same words later: theirs now.
        leave(&run_.store(), &id, STOP_IT);
        let again = run_.launch(cx, |_| {});
        show(&again, cx, &id);
        assert_eq!(again.composer_text(cx), STOP_IT);
    });
}

/// Cleaned up but not saved, the drafts on disk are as they were: the next launch looks again.
#[test]
fn old_drafts_that_couldnt_be_saved_are_looked_through_again() {
    run(async |cx| {
        let run_ = Run::new("old-draft-unsaved");
        let id = left_behind(&run_, RunState::Idle, &[STOP_IT], STOP_IT);
        let db = rusqlite::Connection::open(&run_.db).expect("its database");
        db.execute_batch(
            "CREATE TRIGGER no_saving BEFORE DELETE ON unsent_messages
             BEGIN SELECT RAISE(ABORT, 'disk full'); END;",
        )
        .unwrap();
        let trek = run_.launch(cx, |_| {});
        show(&trek, cx, &id);
        assert_eq!(trek.composer_text(cx), "");
        trek.window(cx, |window, _| window.remove_window());
        assert_eq!(run_.store().unsent_messages().unwrap()[0].text, STOP_IT);
        db.execute_batch("DROP TRIGGER no_saving").unwrap();
        let again = run_.launch(cx, |_| {});
        show(&again, cx, &id);
        assert_eq!(again.composer_text(cx), "");
        again.update(cx, |ws, _| ws.save_unsent());
        assert_eq!(run_.store().unsent_messages().unwrap(), []);
    });
}
