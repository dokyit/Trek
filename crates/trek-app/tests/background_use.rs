//! Background computer use, watched: `trek-mcp computer` tells Trek each step it takes behind the
//! user's windows (`trek_ipc::COMPUTER_ACTIVITY`), and Trek shows it in a picture-in-picture
//! window the user can put away and bring back, and in the thread's working bar.

mod common;

use common::{Trek, open, open_with, run};
use gpui_kit::TestAppContext;
use serde_json::{Value, json};
use std::time::Duration;
use trek_app::ipc::{Call, Reply};
use trek_core::RunState;
use trek_core::settings::{FollowUp, OtherThreads};

/// A step as `trek-mcp computer` reports it, in Safari's 800x600 window.
fn step(action: &str, detail: &str, point: Option<(f64, f64)>) -> Value {
    json!({
        "action": action,
        "detail": detail,
        "window": {"id": 4242, "pid": 42, "app": "Safari", "title": "Docs", "x": 0.0, "y": 0.0, "width": 800.0, "height": 600.0},
        "point": point.map(|(x, y)| json!({"x": x, "y": y})),
        "from": null,
    })
}

/// Ask Trek as `thread`'s computer server does; its answer.
fn call(trek: &Trek, cx: &mut TestAppContext, thread: &str, method: &str, params: Value) -> Reply {
    let (reply, answer) = async_channel::unbounded();
    let call = Call {
        thread: thread.to_string(),
        method: method.into(),
        params,
        reply,
    };
    trek.update(cx, |ws, cx| ws.handle_call(call, cx));
    cx.run_until_parked();
    answer.try_recv().expect("an answer at once")
}

/// Report `params` from `thread`'s session, as the computer server does; Trek's answer.
fn report(trek: &Trek, cx: &mut TestAppContext, thread: &str, params: Value) -> Reply {
    call(trek, cx, thread, trek_ipc::COMPUTER_ACTIVITY, params)
}

/// (sessions, the thread and app on show, where the pointer is, the picture showing).
fn watched(
    trek: &Trek,
    cx: &TestAppContext,
) -> (usize, Option<(String, String, Option<(f64, f64)>)>, bool) {
    trek.read(cx, |ws, cx| {
        let b = ws.background_use.read(cx);
        (
            b.sessions.len(),
            b.current()
                .map(|s| (s.thread.clone(), s.window.app.clone(), s.pointer)),
            b.showing(),
        )
    })
}

async fn working(trek: &Trek, cx: &mut TestAppContext) -> String {
    let id = trek.send(cx, "mock:long 30s");
    let t = id.clone();
    trek.wait(cx, "the turn to start", move |ws| {
        ws.thread(&t)
            .is_some_and(|t| t.run_state == RunState::Working)
    })
    .await;
    id
}

#[test]
fn each_step_is_shown_until_the_turn_ends() {
    run(async |cx| {
        let trek = open(cx);
        let id = working(&trek, cx).await;
        assert_eq!(
            watched(&trek, cx),
            (0, None, false),
            "nothing until the computer is used"
        );
        assert_eq!(
            report(&trek, cx, &id, step("click", "Clicking", Some((20., 30.)))),
            Reply::Done(Ok(json!({})))
        );
        assert_eq!(
            watched(&trek, cx),
            (
                1,
                Some((id.clone(), "Safari".into(), Some((20., 30.)))),
                true
            ),
            "the picture opens"
        );
        // Typing points nowhere: the pointer stays where it was left.
        report(&trek, cx, &id, step("type", "Typing “hi”", None));
        assert_eq!(watched(&trek, cx).1.unwrap().2, Some((20., 30.)));
        trek.read(cx, |ws, cx| {
            assert_eq!(
                ws.background_use.read(cx).current().unwrap().step.detail,
                "Typing “hi”"
            )
        });
        // The working bar says where, with a button to put the picture away and bring it back.
        trek.render(cx);
        assert!(trek.visible(cx, "background-use-chip"));
        trek.click(cx, "background-use-toggle");
        assert!(!watched(&trek, cx).2, "put away");
        // Put away, it stays away as the agent goes on.
        report(
            &trek,
            cx,
            &id,
            step("scroll", "Scrolling down", Some((400., 300.))),
        );
        assert!(!watched(&trek, cx).2);
        trek.render(cx);
        trek.click(cx, "background-use-toggle");
        assert!(watched(&trek, cx).2, "brought back");
        // A report that isn't one (no window) changes nothing.
        report(&trek, cx, &id, json!({"action": "click"}));
        assert_eq!(watched(&trek, cx).0, 1);
        // The turn ends: a moment later the session ends and the picture closes.
        trek.update(cx, |ws, cx| ws.interrupt(&id, cx));
        trek.wait_done(cx, &id, RunState::Idle).await;
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        while watched(&trek, cx) != (0, None, false) {
            assert!(
                std::time::Instant::now() < deadline,
                "the session should end with its turn: {:?}",
                watched(&trek, cx)
            );
            cx.background_executor
                .timer(Duration::from_millis(20))
                .await;
            cx.run_until_parked();
        }
        trek.render(cx);
        assert!(!trek.visible(cx, "background-use-chip"));
    });
}

#[test]
fn the_picture_can_be_turned_off_and_reports_from_gone_threads_are_refused() {
    run(async |cx| {
        let trek = open_with(cx, |s| s.tools.background_pip = false);
        let id = working(&trek, cx).await;
        report(&trek, cx, &id, step("click", "Clicking", Some((1., 2.))));
        let (n, _, showing) = watched(&trek, cx);
        assert_eq!((n, showing), (1, false), "followed, but not shown");
        trek.render(cx);
        assert!(
            trek.visible(cx, "background-use-chip"),
            "the working bar still says where"
        );
        // Shown on request all the same.
        trek.read(cx, |ws, _| ws.background_use.clone())
            .update(cx, |b, cx| b.show(cx));
        cx.run_until_parked();
        assert!(watched(&trek, cx).2);
        // The agent's next step doesn't take it away again.
        report(
            &trek,
            cx,
            &id,
            step("scroll", "Scrolling down", Some((400., 300.))),
        );
        assert!(watched(&trek, cx).2, "still shown after another step");
        // Put away, it goes, and the steps after that don't bring it back.
        trek.read(cx, |ws, _| ws.background_use.clone())
            .update(cx, |b, cx| b.tuck(cx));
        cx.run_until_parked();
        report(&trek, cx, &id, step("click", "Clicking", Some((3., 4.))));
        assert!(!watched(&trek, cx).2, "put away");
        trek.read(cx, |ws, _| ws.background_use.clone())
            .update(cx, |b, cx| b.show(cx));
        cx.run_until_parked();
        assert!(matches!(
            report(&trek, cx, "no-such-thread", step("click", "Clicking", None)),
            Reply::Done(Err(_))
        ));
        // A session's key for reporting doesn't bring the sub-agent tools when they're off.
        trek.update(cx, |ws, _| ws.settings.tools.orchestration = false);
        let (reply, answer) = async_channel::unbounded();
        trek.update(cx, |ws, cx| {
            ws.handle_call(
                Call {
                    thread: id.clone(),
                    method: "list_models".into(),
                    params: json!({}),
                    reply,
                },
                cx,
            )
        });
        assert!(
            matches!(answer.try_recv(), Ok(Reply::Done(Err(e))) if e.contains("Sub-agent tools are off"))
        );
        assert_eq!(
            report(&trek, cx, &id, step("key", "Pressing return", None)),
            Reply::Done(Ok(json!({}))),
            "reports still come in"
        );
        trek.update(cx, |ws, cx| ws.interrupt(&id, cx));
        trek.wait_done(cx, &id, RunState::Idle).await;
    });
}

/// The picture's Stop takes the computer back and no more: the turn works on, the agent's next step
/// is refused, and it may use the computer again once the user has written to it.
#[test]
fn the_picture_s_stop_takes_the_computer_back_and_the_thread_works_on() {
    run(async |cx| {
        let trek = open(cx);
        let id = working(&trek, cx).await;
        let stopped = |trek: &Trek, cx: &mut TestAppContext| match call(
            trek,
            cx,
            &id,
            trek_ipc::COMPUTER_STOPPED,
            json!({}),
        ) {
            Reply::Done(Ok(v)) => v["stopped"] == json!(true),
            _ => panic!("no answer"),
        };
        report(&trek, cx, &id, step("type", "Typing “hi”", None));
        assert!(watched(&trek, cx).2, "the picture is up");
        assert!(!stopped(&trek, cx));
        let b = trek.read(cx, |ws, _| ws.background_use.clone());
        cx.update(|cx| trek_app::background_use::BackgroundUse::stop_current(&b, cx));
        cx.run_until_parked();
        assert_eq!(watched(&trek, cx), (0, None, false), "gone at once");
        assert!(stopped(&trek, cx));
        // The step that was under way doesn't bring it back.
        report(&trek, cx, &id, step("type", "Typing “hi”", None));
        assert_eq!(watched(&trek, cx), (0, None, false));
        let at_work = |trek: &Trek, cx: &TestAppContext| {
            trek.read(cx, |ws, _| ws.thread(&id).unwrap().run_state)
        };
        assert_eq!(at_work(&trek, cx), RunState::Working, "the turn goes on");
        // What an agent sends doesn't lift it; what the user types does.
        trek.update(cx, |ws, cx| ws.send_to(&id, "carry on".into(), vec![], cx));
        assert!(stopped(&trek, cx));
        // Nor what they queue for after this turn, while it runs.
        trek.update(cx, |ws, cx| {
            ws.send_typed_to(
                &id,
                "then the tests".into(),
                vec![],
                Some(FollowUp::Queue),
                cx,
            )
        });
        assert!(stopped(&trek, cx));
        trek.render(cx);
        trek.type_text(cx, "you can use it again");
        trek.press(cx, "enter");
        assert!(!stopped(&trek, cx));
        report(&trek, cx, &id, step("click", "Clicking", Some((20., 30.))));
        assert!(watched(&trek, cx).2, "and it's watched again");
        // So does what they say by another way than a composer (a bot's chat, a retry).
        cx.update(|cx| trek_app::background_use::BackgroundUse::stop_current(&b, cx));
        assert!(stopped(&trek, cx));
        trek.update(cx, |ws, cx| {
            ws.send_own(&id, "go on".into(), vec![], None, cx)
        });
        assert!(!stopped(&trek, cx));
        // Words from before Stop that only now were ready to go (what's with them was being copied)
        // don't.
        report(&trek, cx, &id, step("click", "Clicking", Some((20., 30.))));
        let before = trek_core::queue::stamp();
        cx.update(|cx| trek_app::background_use::BackgroundUse::stop_current(&b, cx));
        trek.update(cx, |ws, cx| {
            ws.send_said(&id, "and this".into(), vec![], None, before, cx)
        });
        assert!(stopped(&trek, cx));
        trek.update(cx, |ws, cx| {
            ws.send_own(&id, "go on".into(), vec![], None, cx)
        });
        assert!(!stopped(&trek, cx));
        // What waits in the queue from before Stop doesn't lift it once it goes; what's queued
        // after does.
        report(&trek, cx, &id, step("click", "Clicking", Some((20., 30.))));
        cx.update(|cx| trek_app::background_use::BackgroundUse::stop_current(&b, cx));
        assert!(stopped(&trek, cx));
        for lifts in [false, true] {
            if lifts {
                trek.update(cx, |ws, cx| {
                    let later = Some(FollowUp::Queue);
                    ws.send_typed_to(&id, "and use it".into(), vec![], later, cx)
                });
                assert!(stopped(&trek, cx), "not while it waits");
            }
            trek.update(cx, |ws, cx| ws.queue_send_now(&id, 0, cx))
                .unwrap();
            assert_eq!(stopped(&trek, cx), !lifts);
        }
        trek.update(cx, |ws, cx| ws.interrupt(&id, cx));
    });
}

/// What another thread's agent sends isn't the user's word, also when the user sends it on from its
/// row: the computer stays taken back until they write themselves.
#[test]
fn another_threads_message_does_not_give_the_computer_back() {
    run(async |cx| {
        let trek = open(cx);
        trek.update(cx, |ws, _| {
            ws.settings.permissions.other_threads = OtherThreads::Project
        });
        let from = trek.quiet_thread(cx);
        trek.quiet_thread(cx);
        let id = working(&trek, cx).await;
        assert_ne!(from, id);
        report(&trek, cx, &id, step("type", "Typing “hi”", None));
        let b = trek.read(cx, |ws, _| ws.background_use.clone());
        cx.update(|cx| trek_app::background_use::BackgroundUse::stop_current(&b, cx));
        let stopped = |cx: &mut TestAppContext| {
            trek.read(cx, |ws, cx| ws.background_use.read(cx).stopped(&id))
        };
        assert!(stopped(cx));
        for when in ["now", "after_turn"] {
            trek.update(cx, |ws, cx| {
                ws.send_to_thread(&from, &id, Some("Use the computer."), Some(when), cx)
            })
            .expect("sent");
            assert!(stopped(cx), "{when}");
        }
        let said = trek.read(cx, |ws, _| {
            let queued = &ws.live[&id].queued;
            queued.iter().map(|q| q.said).collect::<Vec<_>>()
        });
        assert_eq!(said, [None]);
        trek.update(cx, |ws, cx| ws.queue_send_now(&id, 0, cx))
            .expect("sent on");
        assert!(stopped(cx), "sent on from its row");
        trek.update(cx, |ws, cx| {
            ws.send_own(&id, "go on".into(), vec![], None, cx)
        });
        assert!(!stopped(cx));
        trek.update(cx, |ws, cx| ws.interrupt(&id, cx));
    });
}

#[test]
fn the_chip_fits_a_narrow_thread_pane() {
    run(async |cx| {
        let trek = open(cx);
        let id = working(&trek, cx).await;
        report(&trek, cx, &id, step("click", "Clicking", Some((20., 30.))));
        // The sidebar and a tools panel leave the thread a few hundred points.
        cx.simulate_window_resize(
            trek.window,
            gpui_kit::size(gpui_kit::px(800.), gpui_kit::px(700.)),
        );
        trek.render(cx);
        let (bar, chip) = (
            trek.bounds(cx, "working-bar").expect("the bar"),
            trek.bounds(cx, "background-use-chip").expect("the chip"),
        );
        assert!(
            chip.right() <= bar.right(),
            "the chip ends inside the bar: {chip:?} in {bar:?}"
        );
        assert!(
            trek.visible(cx, "background-use-toggle"),
            "and its button is on screen"
        );
        trek.update(cx, |ws, cx| ws.interrupt(&id, cx));
        trek.wait_done(cx, &id, RunState::Idle).await;
    });
}

#[test]
fn once_computer_use_is_on_it_works_in_the_background_watched() {
    let tools = trek_core::settings::Tools::default();
    assert!(
        !tools.computer_use,
        "computer use itself stays off until the user turns it on"
    );
    assert!(
        tools.computer_background && tools.background_pip,
        "once on, it works in the background, watched"
    );
}

#[test]
fn the_tools_page_switches_background_use_and_its_picture() {
    run(async |cx| {
        let trek = open(cx);
        trek.update(cx, |ws, cx| {
            ws.navigate(
                trek_app::workspace::Route::Settings(trek_app::workspace::SettingsPage::Tools),
                cx,
            )
        });
        // Tall enough for the computer use rows without scrolling.
        cx.simulate_window_resize(
            trek.window,
            gpui_kit::size(gpui_kit::px(1280.), gpui_kit::px(2400.)),
        );
        trek.render(cx);
        if !trek_app::words::is_mac() {
            assert!(
                !trek.visible(cx, "computer-background"),
                "Windows' computer use works in front; Linux has none"
            );
            return;
        }
        assert!(trek.visible(cx, "computer-background") && trek.visible(cx, "background-pip"));
        trek.click(cx, "background-pip");
        trek.render(cx);
        assert!(!trek.read(cx, |ws, _| ws.settings.tools.background_pip));
        // Working in front, there's no picture to show.
        trek.click(cx, "computer-background");
        trek.render(cx);
        assert!(!trek.read(cx, |ws, _| ws.settings.tools.computer_background));
        assert!(!trek.visible(cx, "background-pip"));
    });
}
