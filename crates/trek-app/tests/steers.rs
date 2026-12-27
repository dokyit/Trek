//! What the user sends while an agent waits on something: read within seconds, with what it waited
//! on still going, or said to be in the way, with Send now (`workspace::steers`).

mod common;

use common::{Trek, open, run};
use gpui_kit::TestAppContext;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;
use trek_agents::{AgentEvent, ClaudeReplay, Command, STEER_GRACE};
use trek_app::workspace::{Clock, Route, Workspace};
use trek_core::limit::{CONTINUE, Pause, Unheard};
use trek_core::settings::FollowUp;
use trek_core::store::{Item, Store, ToolStatus, now_ms};
use trek_core::{AgentId, RunState};
use trek_remote as tr;

/// A thread on screen whose agent is on a call, `prompt`'s.
async fn waiting_on(trek: &Trek, cx: &mut TestAppContext, prompt: &str) -> String {
    let id = trek.send(cx, prompt);
    let tid = id.clone();
    trek.wait(cx, "a call to run", move |ws| {
        call(ws, &tid).is_some_and(|(status, _)| status == ToolStatus::Running)
    })
    .await;
    id
}

/// The first call in `id`'s transcript: how it stands, and what it gave.
fn call(ws: &Workspace, id: &str) -> Option<(ToolStatus, String)> {
    ws.live.get(id)?.items.iter().find_map(|i| match i {
        Item::Tool { status, output, .. } => Some((*status, output.clone())),
        _ => None,
    })
}

/// The mock's `gh run watch` still runs in the turn.
fn watching(ws: &Workspace, id: &str) -> bool {
    ws.live.get(id).is_some_and(|l| {
        l.items.iter().any(|i| {
            matches!(i, Item::Tool { detail, status: ToolStatus::Running, .. }
                if detail.starts_with("gh run watch"))
        })
    })
}

/// Where `text` is in `id`'s transcript, among the user's messages.
fn said_at(ws: &Workspace, id: &str, text: &str) -> Option<usize> {
    (ws.live[id].items.iter()).position(|i| matches!(i, Item::User { text: t, .. } if t == text))
}

fn heard(ws: &Workspace, id: &str, text: &str) -> bool {
    let items = &ws.live[id].items;
    let Some(asked) = items
        .iter()
        .position(|i| matches!(i, Item::User { text: t, .. } if t == text))
    else {
        return false;
    };
    items
        .iter()
        .skip(asked)
        .any(|i| matches!(i, Item::Assistant { .. }))
}

fn says(trek: &Trek, cx: &TestAppContext, id: &str) -> Vec<String> {
    trek.read(cx, |ws, _| {
        ws.steers(id).into_iter().map(|s| s.says).collect()
    })
}

/// Let `time` pass on the app's clock.
fn pass(cx: &mut TestAppContext, time: Duration) {
    cx.background_executor.advance_clock(time);
    cx.run_until_parked();
}

#[test]
fn a_message_is_read_while_the_command_it_waited_behind_goes_on() {
    run(async |cx| {
        let trek = open(cx);
        let id = waiting_on(&trek, cx, "mock:wait 600s").await;
        trek.send(cx, "what is 2+3?");
        // A step that's about to end by itself is let. Till the agent reads it, the message is
        // its row, and not in the transcript.
        pass(cx, STEER_GRACE - Duration::from_millis(100));
        trek.read(cx, |ws, _| {
            assert_eq!(call(ws, &id).unwrap().0, ToolStatus::Running);
            assert_eq!(ws.steers(&id).len(), 1, "its row, at once");
            assert_eq!(said_at(ws, &id, "what is 2+3?"), None);
        });
        pass(cx, Duration::from_millis(200));
        trek.wait_done(cx, &id, RunState::Idle).await;
        trek.read(cx, |ws, _| {
            assert!(heard(ws, &id, "what is 2+3?"));
            let (status, output) = call(ws, &id).unwrap();
            assert_eq!(status, ToolStatus::Done, "{output}");
            let running: Vec<&str> = (ws.live[&id].background.iter())
                .map(|b| b.task.title.as_str())
                .collect();
            assert_eq!(running, ["gh run watch 4711 --exit-status"]);
            assert!(ws.steers(&id).is_empty());
        });
    });
}

#[test]
fn the_button_sends_what_is_written_during_a_turn_and_stops_it_otherwise() {
    run(async |cx| {
        let trek = open(cx);
        let id = waiting_on(&trek, cx, "mock:wait 600s").await;
        trek.render(cx);
        assert!(trek.visible(cx, "stop") && !trek.visible(cx, "send"));
        trek.type_text(cx, "what is 2+3?");
        trek.render(cx);
        assert!(trek.visible(cx, "send") && !trek.visible(cx, "stop"));
        // It does what Enter does: the message waits as its row, and the turn goes on.
        trek.click(cx, "send");
        trek.read(cx, |ws, _| {
            assert_eq!(ws.steers(&id).len(), 1);
            assert_eq!(call(ws, &id).unwrap().0, ToolStatus::Running);
        });
        trek.render(cx);
        assert!(trek.visible(cx, "stop") && !trek.visible(cx, "send"));
    });
}

/// The agent is changed under a message that waits: its turn is cut, and the row goes in the
/// transcript (nothing reads the message now, and a later turn isn't told the user has written).
#[test]
fn a_waiting_message_s_row_goes_when_its_agent_is_changed() {
    run(async |cx| {
        let trek = open(cx);
        let id = waiting_on(&trek, cx, "mock:wait 600s stuck").await;
        trek.send(cx, "use the staging key instead");
        pass(cx, STEER_GRACE);
        assert_eq!(says(&trek, cx, &id).len(), 1);
        trek.read(cx, |ws, _| {
            assert!(ws.ipc.as_ref().unwrap().user_has_written(&id))
        });
        trek.update(cx, |ws, cx| {
            let prefs = trek_app::workspace::Prefs {
                agent: AgentId::Acp("cursor".into()),
                model: None,
                ..ws.prefs_in(&trek_app::workspace::Scope::Main)
            };
            ws.set_prefs_in(&trek_app::workspace::Scope::Main, prefs, cx);
        });
        pass(cx, Duration::from_secs(2));
        assert!(says(&trek, cx, &id).is_empty());
        assert!(!trek.visible(cx, ("steer-row", 0usize)));
        trek.read(cx, |ws, _| {
            let ipc = ws.ipc.as_ref().expect("Trek's own tools");
            assert!(!ipc.user_has_written(&id), "a wait would still end for it");
            assert!(said_at(ws, &id, "use the staging key instead").is_some());
        });
    });
}

/// The agent is changed with a message waiting, and the user writes again at once: the new agent
/// is handed what was said, that message with it, and the chat has it ahead of the stop.
#[test]
fn a_message_that_waited_is_in_what_the_next_agent_is_handed() {
    run(async |cx| {
        let trek = open(cx);
        let work = trek.update(cx, |ws, cx| ws.add_account(&common::mock(), cx));
        let work = work.expect("an account");
        let id = waiting_on(&trek, cx, "mock:wait 600s stuck").await;
        let text = "use the staging key instead";
        trek.send(cx, text);
        let scope = trek_app::workspace::Scope::Main;
        trek.update(cx, |ws, cx| {
            assert!(said_at(ws, &id, text).is_none(), "it waits");
            let prefs = trek_app::workspace::Prefs {
                account: Some(work.clone()),
                ..ws.prefs_in(&scope)
            };
            ws.set_prefs_in(&scope, prefs, cx);
            let said = said_at(ws, &id, text).expect("in the chat");
            assert!(
                matches!(&ws.live[&id].items[said + 1], Item::Notice { text }
                    if *text == trek_core::store::INTERRUPTED),
                "{:?}",
                ws.live[&id].items[said + 1]
            );
            ws.send_to(&id, "Then deploy.".into(), vec![], cx);
        });
        trek.wait_done(cx, &id, RunState::Idle).await;
        let took = took(&trek, cx, &id);
        let handed = took.join("\n");
        assert_eq!(handed.matches(text).count(), 1, "{took:?}");
        assert!(handed.find(text) < handed.find("Then deploy."), "{took:?}");
    });
}

/// A thread archived with a message waiting keeps it in its chat.
#[test]
fn a_waiting_message_stays_in_the_chat_of_an_archived_thread() {
    run(async |cx| {
        let trek = open(cx);
        let id = waiting_on(&trek, cx, "mock:wait 600s stuck").await;
        let text = "use the staging key instead";
        trek.send(cx, text);
        trek.update(cx, |ws, cx| {
            ws.archive(&id, cx);
            let kept = ws.store.items(&id).unwrap();
            let said = (kept.iter())
                .filter(|i| matches!(i, Item::User { text: t, .. } if t == text))
                .count();
            assert_eq!(said, 1, "{kept:?}");
            let ipc = ws.ipc.as_ref().expect("Trek's own tools");
            assert!(!ipc.user_has_written(&id), "a wait would still end for it");
        });
    });
}

/// Sent in the middle of a sentence, a message with a row adds nothing to the chat: the sentence
/// goes on where it is, and isn't there again in full once it's done.
#[test]
fn a_message_that_waits_doesnt_cut_a_sentence_in_two() {
    run(async |cx| {
        let trek = open(cx);
        let id = waiting_on(&trek, cx, "mock:wait 600s stuck").await;
        let say = |cx: &mut TestAppContext, ev: AgentEvent| {
            trek.update(cx, |ws, cx| ws.apply_events(&id, vec![ev], cx))
        };
        say(cx, AgentEvent::TextDelta("The tests ".into()));
        trek.send(cx, "use the staging key instead");
        say(cx, AgentEvent::TextDelta("pass now.".into()));
        say(cx, AgentEvent::TextDone("The tests pass now.".into()));
        let said: Vec<String> = (trek.items(cx, &id).into_iter())
            .filter_map(|i| match i {
                Item::Assistant { text } if text.contains("tests") => Some(text),
                _ => None,
            })
            .collect();
        assert_eq!(said, ["The tests pass now."]);
    });
}

/// However the turn ends, a message it never read goes ahead of what it ended on, which stays the
/// chat's last word on it.
#[test]
fn an_unread_message_goes_ahead_of_what_its_turn_ended_on() {
    run(async |cx| {
        let trek = open(cx);
        let limit = "You've hit your session limit · resets 7:40pm (America/New_York)";
        for (result, error) in [
            ("All done.", false),
            ("API Error: 400 bad request", true),
            (limit, true),
        ] {
            let text = "What is 2+3?";
            let mut claude = at_a_step(&trek, cx, &[text]);
            match error {
                true => {
                    let failed = json!({"type":"result","subtype":"success","is_error":true,"result":result,"session_id":"s"});
                    claude.says(&trek, cx, [failed]);
                }
                // (Claude Code goes on to what waits by itself. Not every agent does.)
                false => {
                    let answer = AgentEvent::TextDone(result.into());
                    let done = AgentEvent::TurnComplete { error: None };
                    claude.tell(&trek, cx, vec![answer, done]);
                }
            }
            let items = trek.items(cx, &claude.id);
            let at = trek.read(cx, |ws, _| said_at(ws, &claude.id, text));
            let after = &items[at.expect("in the chat") + 1..];
            assert!(
                !after.is_empty()
                    && (after.iter()).all(|i| {
                        trek_core::rewind::ends_turn(i) || matches!(i, Item::Notice { .. })
                    }),
                "{result}: {items:?}"
            );
        }
    });
}

/// Its turn gone and another begun before Trek has looked again: the message isn't shown in the
/// new one, and that one isn't asked to make way for it.
#[test]
fn a_message_isnt_carried_into_a_turn_that_begins_at_once() {
    run(async |cx| {
        let trek = open(cx);
        let id = waiting_on(&trek, cx, "mock:wait 600s stuck").await;
        trek.send(cx, "use the staging key instead");
        pass(cx, STEER_GRACE);
        assert_eq!(says(&trek, cx, &id).len(), 1);
        let (tx, asked) = async_channel::unbounded();
        trek.update(cx, |ws, _| {
            let live = ws.live.get_mut(&id).unwrap();
            live.turn_started = Some(std::time::Instant::now());
            live.commands = Some(tx);
        });
        assert!(says(&trek, cx, &id).is_empty());
        pass(cx, Duration::from_secs(3));
        assert!(says(&trek, cx, &id).is_empty());
        assert!(!trek.visible(cx, ("steer-row", 0usize)));
        assert!(
            !std::iter::from_fn(|| asked.try_recv().ok()).any(|c| matches!(c, Command::MakeWay)),
            "the new turn was asked to make way"
        );
    });
}

/// A turn that begins drops the last one's signal there and then, before Trek has looked again:
/// one of its waits mustn't end for a message of the old turn.
#[test]
fn a_turn_that_begins_drops_the_last_ones_signal_at_once() {
    run(async |cx| {
        let trek = open(cx);
        let id = waiting_on(&trek, cx, "mock:wait 600s stuck").await;
        trek.send(cx, "use the staging key instead");
        trek.read(cx, |ws, _| {
            assert!(ws.ipc.as_ref().unwrap().user_has_written(&id))
        });
        // The turn is gone with nothing said, and the next message begins one.
        trek.update(cx, |ws, _| {
            ws.live.get_mut(&id).unwrap().turn_started = None
        });
        trek.send(cx, "go on");
        trek.read(cx, |ws, _| {
            assert!(!ws.ipc.as_ref().unwrap().user_has_written(&id))
        });
    });
}

/// A call that waits for the user's yes isn't asked to make way: moved to the background, it
/// could go on without it.
#[test]
fn nothing_is_asked_to_make_way_while_the_user_is_asked_something() {
    run(async |cx| {
        let trek = open(cx);
        let id = waiting_on(&trek, cx, "mock:wait 600s stuck").await;
        let (tx, asked) = async_channel::unbounded();
        // The agent's own stays open, or its session ends with it.
        let _agent = trek.update(cx, |ws, _| {
            ws.live.get_mut(&id).unwrap().commands.replace(tx)
        });
        let made_way =
            || std::iter::from_fn(|| asked.try_recv().ok()).any(|c| matches!(c, Command::MakeWay));
        trek.send(cx, "what is 2+3?");
        let card = AgentEvent::PermissionRequest {
            request_id: "ask-1".into(),
            title: "Run command".into(),
            detail: "rm -rf build".into(),
            prompt: None,
            call: None,
        };
        trek.update(cx, |ws, cx| ws.apply_events(&id, vec![card], cx));
        pass(cx, STEER_GRACE);
        pass(cx, Duration::from_secs(3));
        assert!(!made_way(), "a card was up");
        // Once it's answered, it is.
        let answered = AgentEvent::PermissionResolved {
            request_id: "ask-1".into(),
        };
        trek.update(cx, |ws, cx| ws.apply_events(&id, vec![answered], cx));
        pass(cx, Duration::from_secs(2));
        assert!(made_way());
    });
}

#[test]
fn what_cant_be_left_running_is_named_and_send_now_stops_it() {
    run(async |cx| {
        let trek = open(cx);
        let id = waiting_on(&trek, cx, "mock:wait 600s stuck").await;
        trek.send(cx, "use the staging key instead");
        pass(cx, STEER_GRACE);
        pass(cx, Duration::from_secs(5));
        let waits = "Waiting for linear wait_for_issue TRAIL-12 to finish";
        assert_eq!(says(&trek, cx, &id), [waits]);
        assert!(trek.visible(cx, ("steer-row", 0usize)));
        // The iPhone and the web remote are told the same.
        let row = row(&trek, cx, &id);
        assert_eq!(
            row.steers,
            [tr::Steer {
                text: "use the staging key instead".into(),
                says: waits.into(),
                send_now: true,
                ..Default::default()
            }]
        );
        assert!(row.queued.is_empty(), "it isn't held back: it's been sent");

        trek.click(cx, ("steer-now", 0usize));
        trek.wait_done(cx, &id, RunState::Idle).await;
        trek.read(cx, |ws, _| {
            assert!(heard(ws, &id, "use the staging key instead"));
            let (status, output) = call(ws, &id).unwrap();
            assert_eq!(status, ToolStatus::Interrupted);
            assert_eq!(output, trek_agents::STOPPED_TO_READ);
            // The turn went on with it: nothing was interrupted, and it wasn't sent twice.
            let items = &ws.live[&id].items;
            assert!(
                !items
                    .iter()
                    .any(|i| matches!(i, Item::Notice { text } if text == "Interrupted"))
            );
            let sent = items.iter().filter(|i| matches!(i, Item::User { .. }));
            assert_eq!(sent.count(), 2);
        });
    });
}

#[test]
fn the_phone_has_a_message_read_now_once() {
    run(async |cx| {
        let trek = open(cx);
        let id = waiting_on(&trek, cx, "mock:wait 600s stuck").await;
        trek.send(cx, "stop at the first failure");
        pass(cx, STEER_GRACE);
        let now = |text: &str| tr::QueueActionRequest {
            thread_id: id.clone(),
            index: 0,
            reset: false,
            text: text.into(),
            action: tr::QueueAction::ReadNow,
        };
        let err = act(&trek, cx, now("something else")).unwrap_err();
        assert_eq!(err.code, tr::ErrorCode::Conflict);
        assert_eq!(act(&trek, cx, now("stop at the first failure")), Ok(None));
        trek.wait_done(cx, &id, RunState::Idle).await;
        let err = act(&trek, cx, now("stop at the first failure")).unwrap_err();
        assert_eq!(err.message, "It's been read already.");
    });
}

#[test]
fn send_now_pressed_again_asks_the_agent_once() {
    run(async |cx| {
        let trek = open(cx);
        let id = waiting_on(&trek, cx, "mock:wait 600s stuck").await;
        let (tx, asked) = async_channel::unbounded();
        // The agent's own stays open, or its session ends with it.
        let _agent = trek.update(cx, |ws, _| {
            ws.live.get_mut(&id).unwrap().commands.replace(tx)
        });
        trek.send(cx, "stop at the first failure");
        pass(cx, STEER_GRACE);
        for _ in 0..2 {
            trek.update(cx, |ws, cx| ws.steer_now(&id, cx)).unwrap();
        }
        let presses = std::iter::from_fn(|| asked.try_recv().ok())
            .filter(|c| matches!(c, Command::ReadNow))
            .count();
        assert_eq!(presses, 1);
        // With nobody there to take it, that's said, and it can be pressed again.
        drop(asked);
        pass(cx, Duration::from_secs(11));
        let err = trek.update(cx, |ws, cx| ws.steer_now(&id, cx)).unwrap_err();
        assert!(err.contains("Send it again"), "{err}");
        assert!(row(&trek, cx, &id).steers[0].send_now);
    });
}

/// A message held behind git work hasn't reached the agent: no wait of Trek's ends for it yet.
#[test]
fn a_message_held_behind_git_work_isnt_told_of_until_it_goes() {
    run(async |cx| {
        let trek = open(cx);
        let id = waiting_on(&trek, cx, "mock:wait 600s stuck").await;
        trek.update(cx, |ws, _| ws.live.get_mut(&id).unwrap().stall_git(false));
        trek.send(cx, "use the staging key instead");
        trek.read(cx, |ws, _| {
            assert!(!ws.ipc.as_ref().unwrap().user_has_written(&id))
        });
        trek.update(cx, |ws, cx| ws.end_stalled_git(&id, cx));
        trek.read(cx, |ws, _| {
            assert!(ws.ipc.as_ref().unwrap().user_has_written(&id))
        });
    });
}

/// Where the user may see no row, the message is in the transcript as it's sent: from a phone, and
/// in a side chat or the editor's.
#[test]
fn a_message_from_a_view_with_no_row_is_in_the_transcript_at_once() {
    run(async |cx| {
        let trek = open(cx);
        for from in ["phone", "side", "editor"] {
            trek.update(cx, |ws, cx| ws.navigate(Route::Draft { project: None }, cx));
            let id = waiting_on(&trek, cx, "mock:wait 600s stuck").await;
            let text = "use the staging key instead";
            trek.update(cx, |ws, cx| match from {
                "phone" => {
                    let (reply, _) = tokio::sync::oneshot::channel();
                    let req = tr::SendRequest {
                        thread_id: id.clone(),
                        text: text.into(),
                        mode: Some(tr::SendMode::Steer),
                        images: vec![],
                        consult: None,
                        files: vec![],
                        shows_steers: false,
                    };
                    ws.remote_request(tr::HostRequest::Send { req, reply }, cx);
                }
                _ => {
                    let t = ws.threads.iter_mut().find(|t| t.id == id).unwrap();
                    match from {
                        "side" => t.side_of = Some("another".into()),
                        _ => t.editor_chat = true,
                    }
                    ws.send_to(&id, text.into(), vec![], cx);
                }
            });
            trek.read(cx, |ws, _| {
                assert!(said_at(ws, &id, text).is_some(), "{from}");
                assert!(ws.steers(&id).is_empty(), "{from}: not twice yet");
            });
            pass(cx, STEER_GRACE);
            assert_eq!(
                says(&trek, cx, &id).len(),
                1,
                "{from}: it says why it waits"
            );
            // Read, it isn't put in again.
            trek.update(cx, |ws, cx| {
                ws.apply_events(&id, vec![AgentEvent::Read(text.into())], cx)
            });
            let times = (trek.items(cx, &id).iter())
                .filter(|i| matches!(i, Item::User { text: t, .. } if t == text))
                .count();
            assert_eq!(times, 1, "{from}");
        }
    });
}

/// A failure is said before the message goes, and the agent's process ends on it: that's still what
/// the turn ended on, which recovery goes by.
#[test]
fn a_message_sent_after_a_failure_goes_ahead_of_it() {
    run(async |cx| {
        let trek = open(cx);
        let mut claude = at_a_step(&trek, cx, &[]);
        let why = AgentEvent::Error("Claude Code exited unexpectedly".into());
        claude.tell(&trek, cx, vec![why]);
        let text = "What is 2+3?";
        claude.hears(&trek, cx, text);
        claude.tell(&trek, cx, vec![AgentEvent::Exited]);
        let id = claude.id.clone();
        let items = trek.items(cx, &id);
        let at = trek.read(cx, |ws, _| said_at(ws, &id, text)).expect("said");
        assert!(
            matches!(&items[at + 1], Item::Notice { text } if text.contains("exited unexpectedly")),
            "the note that it was started again: {items:?}"
        );
    });
}

/// Read, a message is saved with the chat at once: it's no longer kept as one that waits.
#[test]
fn a_message_just_read_is_saved_in_the_chat() {
    run(async |cx| {
        let trek = open(cx);
        let id = waiting_on(&trek, cx, "mock:wait 600s stuck").await;
        let text = "use the staging key instead";
        trek.send(cx, text);
        trek.update(cx, |ws, cx| {
            ws.apply_events(&id, vec![AgentEvent::Read(text.into())], cx);
            let kept = ws.store.items(&id).unwrap();
            assert!(
                (kept.iter()).any(|i| matches!(i, Item::User { text: t, .. } if t == text)),
                "{kept:?}"
            );
        });
        assert_eq!(kept(&trek, cx, &id), [""; 0]);
    });
}

/// Another computer draws the row: a message from there is in one place, as one written here.
#[test]
fn a_message_from_a_view_that_shows_the_row_is_only_there() {
    run(async |cx| {
        let trek = open(cx);
        let id = waiting_on(&trek, cx, "mock:wait 600s stuck").await;
        let text = "use the staging key instead";
        trek.update(cx, |ws, cx| {
            let (reply, _) = tokio::sync::oneshot::channel();
            let req = tr::SendRequest {
                thread_id: id.clone(),
                text: text.into(),
                mode: Some(tr::SendMode::Steer),
                images: vec![],
                consult: None,
                files: vec![],
                shows_steers: true,
            };
            ws.remote_request(tr::HostRequest::Send { req, reply }, cx);
        });
        trek.read(cx, |ws, _| {
            assert!(said_at(ws, &id, text).is_none());
            assert_eq!(ws.steers(&id).len(), 1);
        });
    });
}

/// A thread deleted under a message that waits takes the news of it along: brought back or not,
/// no wait of a later turn ends for it.
#[test]
fn a_deleted_thread_leaves_no_message_waiting() {
    run(async |cx| {
        let trek = open(cx);
        let id = waiting_on(&trek, cx, "mock:wait 600s stuck").await;
        trek.send(cx, "use the staging key instead");
        trek.read(cx, |ws, _| {
            assert!(ws.ipc.as_ref().unwrap().user_has_written(&id))
        });
        trek.update(cx, |ws, cx| ws.delete_thread(&id, cx));
        trek.read(cx, |ws, _| {
            assert!(!ws.ipc.as_ref().unwrap().user_has_written(&id))
        });
    });
}

/// A message is in one place at a time: its row until the agent reads it, then the transcript,
/// where it was read. One still unread as the turn stops goes in the transcript there.
#[test]
fn a_message_leaves_its_row_for_the_transcript_as_it_is_read() {
    run(async |cx| {
        let trek = open(cx);
        let id = waiting_on(&trek, cx, "mock:wait 600s stuck").await;
        trek.send(cx, "one");
        pass(cx, Duration::from_secs(1));
        trek.send(cx, "one and two");
        assert_eq!(says(&trek, cx, &id).len(), 2, "each has its row at once");
        assert!(trek.visible(cx, ("steer-row", 1usize)));
        trek.read(cx, |ws, _| {
            assert_eq!(said_at(ws, &id, "one"), None);
            assert_eq!(said_at(ws, &id, "one and two"), None);
        });
        // Read in its own time, whatever the order, and by the words the agent was given.
        let read = |trek: &Trek, cx: &mut TestAppContext, text: &str| {
            trek.update(cx, |ws, cx| {
                ws.apply_events(&id, vec![AgentEvent::Read(text.into())], cx)
            })
        };
        read(&trek, cx, "one and two");
        let waits = "Waiting for linear wait_for_issue TRAIL-12 to finish";
        assert_eq!(says(&trek, cx, &id), [waits]);
        trek.read(cx, |ws, _| {
            assert!(said_at(ws, &id, "one and two").is_some());
            assert_eq!(said_at(ws, &id, "one"), None);
        });
        // An agent's words that aren't the user's change nothing.
        read(&trek, cx, "three");
        assert_eq!(says(&trek, cx, &id), [waits]);

        trek.update(cx, |ws, cx| ws.interrupt(&id, cx));
        trek.wait_done(cx, &id, RunState::Idle).await;
        assert!(says(&trek, cx, &id).is_empty());
        assert!(!trek.visible(cx, ("steer-row", 0usize)));
        trek.read(cx, |ws, _| {
            let (read, unread) = (said_at(ws, &id, "one and two"), said_at(ws, &id, "one"));
            assert!(unread > read, "{read:?} then {unread:?}");
        });
    });
}

/// A thread of Claude Code's: fed its lines (as 2.1.354 writes them, cut to what's read), with what
/// Trek sends it caught.
struct Claude {
    id: String,
    /// The session its lines are of. The mock, which stands in for the process Trek starts next,
    /// keeps what each was sent.
    session: String,
    lines: ClaudeReplay,
    sent: async_channel::Receiver<Command>,
}

impl Claude {
    /// Between turns, with a session that's been spoken to.
    fn new(trek: &Trek, cx: &mut TestAppContext) -> Self {
        let id = trek.quiet_thread(cx);
        let (tx, sent) = async_channel::unbounded();
        trek.update(cx, |ws, _| {
            ws.live.entry(id.clone()).or_default().commands = Some(tx)
        });
        let mut claude = Claude {
            session: format!("session-of-{id}"),
            id,
            lines: ClaudeReplay::default(),
            sent,
        };
        let (first, _) = claude.lines.prompt("Send one out.");
        for line in [state(&first, "started"), init(), done("STARTED")] {
            claude.line(&line);
        }
        // Where the session stands is known, so nothing is held to look it up.
        let known = AgentEvent::Started {
            native_id: claude.session.clone(),
            model: None,
        };
        claude.tell(trek, cx, vec![known, AgentEvent::Mark("a-mark".into())]);
        claude
    }

    /// What Trek is told for a line of Claude's.
    fn line(&mut self, line: &Value) -> Vec<AgentEvent> {
        let mut line = line.clone();
        if line["session_id"].is_string() {
            line["session_id"] = json!(self.session);
        }
        self.lines.line(&line)
    }

    fn tell(&self, trek: &Trek, cx: &mut TestAppContext, events: Vec<AgentEvent>) {
        trek.update(cx, |ws, cx| ws.apply_events(&self.id, events, cx));
    }

    fn says(
        &mut self,
        trek: &Trek,
        cx: &mut TestAppContext,
        lines: impl IntoIterator<Item = Value>,
    ) {
        for line in lines {
            let events = self.line(&line);
            self.tell(trek, cx, events);
        }
    }

    /// `says`, with all of it in one look of Trek's.
    fn says_at_once(&mut self, trek: &Trek, cx: &mut TestAppContext, lines: &[Value]) {
        let events = lines.iter().flat_map(|l| self.line(l)).collect();
        self.tell(trek, cx, events);
    }

    /// A while goes by in which Claude says nothing: what it took in is in the session's file.
    fn later(&mut self, trek: &Trek, cx: &mut TestAppContext) {
        let events = self.lines.later();
        self.tell(trek, cx, events);
    }

    /// Its process ends.
    fn dies(&self, trek: &Trek, cx: &mut TestAppContext) {
        let mut events = vec![AgentEvent::Exited];
        if trek.read(cx, |ws, _| ws.turn_running(&self.id)) {
            let why = AgentEvent::Error("Claude Code exited unexpectedly".into());
            events.insert(0, why);
        }
        self.tell(trek, cx, events);
    }

    /// What Trek has sent since the last look.
    fn sent(&self) -> Vec<Command> {
        std::iter::from_fn(|| self.sent.try_recv().ok()).collect()
    }

    /// The messages among them (`named`).
    fn prompts(&self) -> Vec<String> {
        (self.sent().into_iter())
            .filter_map(|c| match c {
                Command::Prompt { text, images } => Some(named(&text, &images)),
                _ => None,
            })
            .collect()
    }

    /// The user writes: the uuid it went to Claude with, once.
    fn hears(&mut self, trek: &Trek, cx: &mut TestAppContext, text: &str) -> String {
        self.hears_with(trek, cx, text, &[])
    }

    fn hears_with(
        &mut self,
        trek: &Trek,
        cx: &mut TestAppContext,
        text: &str,
        pictures: &[&str],
    ) -> String {
        let pictures: Vec<PathBuf> = pictures.iter().map(PathBuf::from).collect();
        match pictures.is_empty() {
            true => _ = trek.send(cx, text),
            false => trek.update(cx, |ws, cx| {
                ws.send_to(&self.id, text.into(), pictures.clone(), cx)
            }),
        }
        assert_eq!(
            self.prompts(),
            [named(text, &pictures)],
            "at once, and once"
        );
        let (uuid, events) = self.lines.prompt(text);
        self.tell(trek, cx, events);
        uuid
    }

    /// The user writes as Claude begins a turn by itself, which Trek hasn't heard of.
    /// `turn_first`: its first line was with the driver before the message was.
    fn crosses(
        &mut self,
        trek: &Trek,
        cx: &mut TestAppContext,
        text: &str,
        turn_first: bool,
    ) -> String {
        trek.read(cx, |ws, _| assert!(!ws.turn_running(&self.id)));
        // (Typed, a command would be picked from the list first.)
        trek.update(cx, |ws, cx| ws.send_to(&self.id, text.into(), vec![], cx));
        assert_eq!(self.prompts(), [text], "at once, and once");
        let mut events = vec![];
        if turn_first {
            events = self.line(&init());
        }
        let (uuid, told) = self.lines.prompt(text);
        events.extend(told);
        if !turn_first {
            events.extend(self.line(&init()));
        }
        self.tell(trek, cx, events);
        self.says(trek, cx, [state(&uuid, "queued")]);
        uuid
    }
}

/// A message by its words, and the pictures with it.
fn named(text: &str, pictures: &[PathBuf]) -> String {
    let name = text.to_string() + &" [picture]".repeat(pictures.len());
    name.trim().to_string()
}

fn init() -> Value {
    json!({"type":"system","subtype":"init","session_id":"s","model":"claude-haiku-4-5"})
}

fn state(uuid: &str, state: &str) -> Value {
    json!({"type":"command_lifecycle","command_uuid":uuid,"state":state,"session_id":"s"})
}

fn echo(uuid: &str, text: &str) -> Value {
    json!({"type":"user","message":{"role":"user","content":[{"type":"text","text":text}]},"session_id":"s","parent_tool_use_id":null,"uuid":uuid,"isReplay":true})
}

fn runs(id: &str, command: &str) -> Value {
    json!({"type":"assistant","parent_tool_use_id":null,"message":{"content":[{"type":"tool_use","id":id,"name":"Bash","input":{"command":command}}]}})
}

fn ran(id: &str) -> Value {
    json!({"type":"user","parent_tool_use_id":null,"message":{"role":"user","content":[{"type":"tool_result","tool_use_id":id,"content":"(Bash completed with no output)","is_error":false}]}})
}

fn answers(text: &str) -> Value {
    json!({"type":"assistant","parent_tool_use_id":null,"message":{"content":[{"type":"text","text":text}]}})
}

fn done(text: &str) -> Value {
    json!({"type":"result","subtype":"success","is_error":false,"result":text,"session_id":"s"})
}

/// Claude Code begins a turn by itself when a sub-agent of its own writes or reports back, a
/// background command ends or a prompt it scheduled comes due. What the user sends into it is
/// waited for and read as in any turn, from its first moment, when there's no output yet.
#[test]
fn a_message_in_a_turn_the_agent_began_itself_is_read_as_in_any_other() {
    run(async |cx| {
        let trek = open(cx);
        let mut claude = Claude::new(&trek, cx);
        let id = claude.id.clone();
        claude.says(&trek, cx, [init()]);
        trek.read(cx, |ws, _| assert!(ws.turn_running(&id), "it's at work"));
        let text = "Also say what 2+3 is.";
        let uuid = claude.hears(&trek, cx, text);
        claude.says(
            &trek,
            cx,
            [state(&uuid, "queued"), runs("toolu_1", "sleep 12")],
        );
        pass(cx, STEER_GRACE);
        assert_eq!(says(&trek, cx, &id), ["Waiting for sleep 12 to finish"]);
        let asked = claude.sent();
        assert!(
            asked.iter().any(|c| matches!(c, Command::MakeWay)),
            "the step wasn't asked to make way: {asked:?}"
        );
        assert!(row(&trek, cx, &id).steers[0].send_now);
        trek.update(cx, |ws, cx| ws.steer_now(&id, cx)).unwrap();
        let asked = claude.sent();
        assert!(
            asked.iter().any(|c| matches!(c, Command::ReadNow)),
            "{asked:?}"
        );

        let read = [
            ran("toolu_1"),
            echo(&uuid, text),
            state(&uuid, "started"),
            runs("toolu_2", "cargo build"),
        ];
        claude.says(&trek, cx, read);
        assert!(says(&trek, cx, &id).is_empty(), "gone, the turn still on");
        assert!(trek.read(cx, |ws, _| said_at(ws, &id, text).is_some()));
        // The phone may still show the button, and so may the desktop for a moment.
        claude.sent();
        let now = tr::QueueActionRequest {
            thread_id: id.clone(),
            index: 0,
            reset: false,
            text: text.into(),
            action: tr::QueueAction::ReadNow,
        };
        let err = act(&trek, cx, now).unwrap_err();
        assert_eq!(err.message, "It's been read already.");
        let err = trek.update(cx, |ws, cx| ws.steer_now(&id, cx)).unwrap_err();
        assert_eq!(err, "It's been read already.");
        trek.read(cx, |ws, _| assert!(ws.turn_running(&id)));
        let asked = claude.sent();
        assert!(
            !asked
                .iter()
                .any(|c| matches!(c, Command::MakeWay | Command::ReadNow)),
            "{asked:?}"
        );
    });
}

#[test]
fn stop_ends_a_turn_the_agent_began_itself() {
    run(async |cx| {
        let trek = open(cx);
        let mut claude = Claude::new(&trek, cx);
        let id = claude.id.clone();
        // Pressed before there's any output, too.
        for output in [vec![], vec![runs("toolu_1", "sleep 30")]] {
            claude.says(&trek, cx, [init()].into_iter().chain(output));
            claude.sent();
            trek.update(cx, |ws, cx| ws.interrupt(&id, cx));
            let asked = claude.sent();
            assert!(
                asked.iter().any(|c| matches!(c, Command::Interrupt)),
                "{asked:?}"
            );
            let stopped = json!({"type":"result","subtype":"error_during_execution","is_error":true,"terminal_reason":"aborted_tools","session_id":"s"});
            claude.says(&trek, cx, [stopped]);
            trek.read(cx, |ws, _| assert!(!ws.turn_running(&id)));
        }
    });
}

/// Two turns of Claude's own right after each other, and a message sent between them, which crosses
/// with the beginning of the second: it's sent once, and the thread is at work until it's answered.
#[test]
fn a_message_between_two_turns_the_agent_began_itself_is_answered_once() {
    run(async |cx| {
        let trek = open(cx);
        let mut claude = Claude::new(&trek, cx);
        let id = claude.id.clone();
        claude.says(
            &trek,
            cx,
            [
                init(),
                answers("The first is in."),
                done("The first is in."),
            ],
        );
        trek.read(cx, |ws, _| assert!(!ws.turn_running(&id)));
        let text = "What is 2+3?";
        let uuid = claude.hears(&trek, cx, text);
        for line in [
            init(),
            state(&uuid, "queued"),
            answers("The second is in."),
            done("The second is in."),
            state(&uuid, "started"),
            init(),
            echo(&uuid, text),
            answers("It's 5."),
        ] {
            claude.says(&trek, cx, [line]);
            trek.read(cx, |ws, _| assert!(ws.turn_running(&id)));
        }
        claude.says(&trek, cx, [done("It's 5.")]);
        pass(cx, Duration::from_secs(5));
        trek.read(cx, |ws, _| assert!(!ws.turn_running(&id)));
        let items = trek.items(cx, &id);
        let asked = items.iter().filter(|i| matches!(i, Item::User { .. }));
        assert_eq!(asked.count(), 1);
        assert!(
            matches!(items.iter().rfind(|i| matches!(i, Item::Assistant { .. })), Some(Item::Assistant { text }) if text == "It's 5."),
            "{items:?}"
        );
        let again = claude.sent();
        assert!(
            !again.iter().any(|c| matches!(c, Command::Prompt { .. })),
            "{again:?}"
        );
    });
}

/// Claude Code's lines for a turn whose request the network failed, before it said anything: its
/// own words for it, then the result.
fn offline() -> [Value; 2] {
    let why = "API Error: Connection dropped (ECONNRESET). Check your network, then try again.";
    [
        json!({"type":"assistant","message":{"model":"<synthetic>","role":"assistant","content":[{"type":"text","text":why}]},"parent_tool_use_id":null,"session_id":"s","error":"server_error","is_api_error_message":true,"api_error":"connection_failed"}),
        json!({"type":"result","subtype":"success","is_error":true,"terminal_reason":"api_error","result":why,"session_id":"s"}),
    ]
}

/// Trek's clock runs as the test's does, and it finds the connection there whenever it looks.
fn online(trek: &Trek, cx: &mut TestAppContext) {
    let exec = cx.executor();
    let (start, base) = (exec.now(), now_ms());
    trek.update(cx, move |ws, _| {
        ws.clock = Clock::new(move || base + (exec.now() - start).as_millis() as i64);
        ws.online_probe = Some(Rc::new(|_| {
            let (tx, rx) = async_channel::bounded(1);
            let _ = tx.try_send(true);
            rx
        }));
    });
}

/// Three minutes go by, long enough for Trek to try a turn the network failed again. What it
/// sent meanwhile.
fn sent_later(claude: &Claude, cx: &mut TestAppContext) -> Vec<String> {
    for _ in 0..36 {
        pass(cx, Duration::from_secs(5));
    }
    claude.prompts()
}

/// The user writes as the agent begins a turn by itself: Trek doesn't know of the turn yet, so
/// the message goes out to begin one. It waits in the agent's turn all the same, from the first:
/// it has its row, the step in its way makes way, and it can be sent now.
#[test]
fn a_message_that_crosses_with_a_turn_the_agent_begins_waits_as_any_other() {
    run(async |cx| {
        let trek = open(cx);
        for turn_first in [false, true] {
            let mut claude = Claude::new(&trek, cx);
            let id = claude.id.clone();
            let text = "Also say what 2+3 is.";
            let uuid = claude.crosses(&trek, cx, text, turn_first);
            claude.says(&trek, cx, [runs("toolu_1", "sleep 12")]);
            pass(cx, STEER_GRACE);
            assert_eq!(
                says(&trek, cx, &id),
                ["Waiting for sleep 12 to finish"],
                "turn first: {turn_first}"
            );
            assert_eq!(row(&trek, cx, &id).steers[0].text, text);
            let asked = claude.sent();
            assert!(
                asked.iter().any(|c| matches!(c, Command::MakeWay)),
                "the step wasn't asked to make way: {asked:?}"
            );
            assert!(row(&trek, cx, &id).steers[0].send_now);
            trek.update(cx, |ws, cx| ws.steer_now(&id, cx)).unwrap();
            let asked = claude.sent();
            assert!(
                asked.iter().any(|c| matches!(c, Command::ReadNow)),
                "{asked:?}"
            );
            let read = [
                ran("toolu_1"),
                echo(&uuid, text),
                state(&uuid, "started"),
                answers("It's 5."),
            ];
            claude.says(&trek, cx, read);
            assert_eq!(says(&trek, cx, &id), [""; 0]);
            claude.says(&trek, cx, [done("It's 5.")]);
            trek.read(cx, |ws, _| assert!(!ws.turn_running(&id)));
            assert!(says(&trek, cx, &id).is_empty());
            assert_eq!(sent_later(&claude, cx), [""; 0]);
        }
    });
}

/// The user writes into a turn as it ends, and the agent begins the next by itself at once: Trek
/// knew the message as one of the first turn, and it waits in the second.
#[test]
fn a_message_sent_as_a_turn_ends_waits_in_the_one_the_agent_begins_next() {
    run(async |cx| {
        let trek = open(cx);
        let mut claude = Claude::new(&trek, cx);
        let id = claude.id.clone();
        claude.says(&trek, cx, [init(), answers("The first is in.")]);
        let ended = claude.line(&done("The first is in."));
        let text = "Also say what 2+3 is.";
        let uuid = claude.hears(&trek, cx, text);
        trek.update(cx, |ws, cx| ws.apply_events(&id, ended, cx));
        trek.read(cx, |ws, _| assert!(!ws.turn_running(&id)));
        claude.says(
            &trek,
            cx,
            [init(), state(&uuid, "queued"), runs("toolu_1", "sleep 12")],
        );
        pass(cx, STEER_GRACE);
        assert_eq!(says(&trek, cx, &id), ["Waiting for sleep 12 to finish"]);
        assert!(row(&trek, cx, &id).steers[0].send_now);
        claude.says(&trek, cx, [ran("toolu_1"), echo(&uuid, text)]);
        assert_eq!(says(&trek, cx, &id), [""; 0]);
    });
}

/// What goes again when the connection is back, unless the agent comes to have it first, oldest
/// first.
fn unsent(trek: &Trek, cx: &TestAppContext, id: &str) -> Vec<String> {
    let mut pause = trek.read(cx, |ws, _| {
        let pause = ws.pause(id).filter(|p| p.offline);
        pause.expect("it waits for the connection").clone()
    });
    (pause.take_unsent().iter())
        .map(|m| named(&m.sent.text, &m.sent.images))
        .collect()
}

/// The messages in the session `id`'s agent is on now.
fn took(trek: &Trek, cx: &TestAppContext, id: &str) -> Vec<String> {
    let session = trek.read(cx, |ws, _| ws.thread(id).unwrap().native_id.clone());
    trek_agents::mock::remembered(&session.expect("a session"))
}

/// The user's messages in `id`'s transcript, each with its row.
fn asked(trek: &Trek, cx: &TestAppContext, id: &str) -> Vec<(String, String)> {
    trek.read(cx, |ws, _| {
        let items = &ws.live[id].items;
        (items.ids().iter().zip(items.iter()))
            .filter_map(|(row, i)| match i {
                Item::User { text, .. } => Some((text.clone(), row.clone())),
                _ => None,
            })
            .collect()
    })
}

/// The turn goes again, to the process Trek starts for it, and ends.
async fn goes_again(trek: &Trek, cx: &mut TestAppContext, id: &str) {
    for _ in 0..36 {
        if trek.read(cx, |ws, _| ws.pause(id).is_none()) {
            break;
        }
        pass(cx, Duration::from_secs(5));
    }
    let id = id.to_string();
    trek.wait(cx, "the turn to go again", move |ws| {
        ws.pause(&id).is_none() && !ws.turn_running(&id)
    })
    .await;
}

/// The network fails the turn the agent began by itself, with a message behind it that Trek had
/// sent to begin one. Claude Code still has the message and goes on to it by itself (2.1.354, in
/// `claude-own-turn-offline.jsonl`), so all that goes again is "continue", for the turn that failed.
/// Only once it's in the session's file, though: until then it would go again.
#[test]
fn a_message_behind_a_turn_the_network_failed_isnt_sent_again() {
    run(async |cx| {
        let trek = open(cx);
        online(&trek, cx);
        let text = "What is 2+3?";
        let [said, failed] = offline();
        for (text, then) in [
            (text, vec![answers("It's 5."), done("It's 5.")]),
            // A command isn't echoed.
            ("/compact", vec![done("")]),
            // The network fails the message's own turn as well.
            (text, vec![said, failed]),
        ] {
            let mut claude = Claude::new(&trek, cx);
            let id = claude.id.clone();
            let uuid = claude.crosses(&trek, cx, text, false);
            claude.says(&trek, cx, offline());
            trek.read(cx, |ws, _| assert!(!ws.turn_running(&id)));
            claude.says(&trek, cx, [state(&uuid, "started"), init()]);
            trek.read(cx, |ws, _| assert!(ws.turn_running(&id)));
            if !text.starts_with('/') {
                claude.says(&trek, cx, [echo(&uuid, text)]);
            }
            assert_eq!(unsent(&trek, cx, &id), [text]);
            claude.later(&trek, cx);
            assert_eq!(unsent(&trek, cx, &id), [""; 0]);
            claude.says(&trek, cx, then);
            trek.read(cx, |ws, _| assert!(!ws.turn_running(&id)));
            assert_eq!(sent_later(&claude, cx), [CONTINUE], "{text}");
        }
    });
}

/// The same, with Claude Code's lines in one look of Trek's, as they're 10 ms apart: the thread is
/// at work on the message. One it never went on to is sent again.
#[test]
fn a_message_the_agent_never_went_on_to_after_an_outage_is_sent_again() {
    run(async |cx| {
        let trek = open(cx);
        online(&trek, cx);
        let text = "What is 2+3?";
        for goes_on in [true, false] {
            let mut claude = Claude::new(&trek, cx);
            let id = claude.id.clone();
            let uuid = claude.crosses(&trek, cx, text, true);
            let mut lines = offline().to_vec();
            if goes_on {
                lines.extend([state(&uuid, "started"), init()]);
            }
            claude.says_at_once(&trek, cx, &lines);
            if goes_on {
                assert_eq!(trek.run_state(cx, &id), RunState::Working);
                let end = [echo(&uuid, text), answers("It's 5."), done("It's 5.")];
                claude.says(&trek, cx, end);
            }
            let again = if goes_on { CONTINUE } else { text };
            assert_eq!(sent_later(&claude, cx), [again]);
        }
    });
}

/// The turn that failed was the user's own, with a second message behind it. Claude Code goes on to
/// the second in the same session, so it has the first too: neither goes again.
#[test]
fn what_a_failed_turn_was_sent_isnt_sent_again_once_the_agent_goes_on() {
    run(async |cx| {
        let trek = open(cx);
        online(&trek, cx);
        let mut claude = Claude::new(&trek, cx);
        let id = claude.id.clone();
        let (one, two) = ("Look at the checks.", "What is 2+3?");
        let first = claude.hears(&trek, cx, one);
        claude.says(&trek, cx, [state(&first, "started"), init()]);
        let second = claude.hears(&trek, cx, two);
        claude.says(&trek, cx, [state(&second, "queued"), echo(&first, one)]);
        claude.says(&trek, cx, offline());
        assert_eq!(unsent(&trek, cx, &id), [one, two]);
        let goes_on = [state(&second, "started"), init(), echo(&second, two)];
        claude.says(&trek, cx, goes_on);
        claude.says(&trek, cx, [answers("It's 5."), done("It's 5.")]);
        assert_eq!(unsent(&trek, cx, &id), [""; 0]);
        assert_eq!(sent_later(&claude, cx), [CONTINUE]);
    });
}

/// Several wait behind the turn the network fails, in the same words, with a picture, a picture
/// alone. Claude Code has each for good in its turn, and that one doesn't go again: the others do.
/// It's told by its id, as the last echo has the words of all.
#[test]
fn of_several_that_waited_each_goes_again_until_the_agent_has_that_one() {
    run(async |cx| {
        let trek = open(cx);
        online(&trek, cx);
        let mut claude = Claude::new(&trek, cx);
        let id = claude.id.clone();
        let mut uuids = vec![claude.crosses(&trek, cx, "continue", false)];
        for (text, pictures) in [
            ("continue", &[][..]),
            ("continue", &["/tmp/a.png"][..]),
            ("", &["/tmp/b.png"][..]),
        ] {
            uuids.push(claude.hears_with(&trek, cx, text, pictures));
        }
        claude.says(&trek, cx, offline());
        let all = ["continue", "continue", "continue [picture]", "[picture]"];
        assert_eq!(unsent(&trek, cx, &id), all);
        for (ix, uuid) in uuids.iter().enumerate() {
            claude.says(&trek, cx, [echo(uuid, "[Image #1] continue")]);
            assert_eq!(unsent(&trek, cx, &id), all[ix..], "not in its file yet");
            claude.later(&trek, cx);
            assert_eq!(unsent(&trek, cx, &id), all[ix + 1..]);
        }
        claude.says(&trek, cx, [init(), answers("On it."), done("On it.")]);
        assert_eq!(sent_later(&claude, cx), [CONTINUE]);

        // It has none of them: they go as one, with the pictures.
        let mut claude = Claude::new(&trek, cx);
        claude.crosses(&trek, cx, "continue", false);
        claude.hears_with(&trek, cx, "", &["/tmp/b.png"]);
        claude.hears_with(&trek, cx, "continue", &["/tmp/a.png"]);
        claude.says(&trek, cx, offline());
        let again = "continue\n\ncontinue [picture] [picture]";
        assert_eq!(sent_later(&claude, cx), [again]);
    });
}

/// The agent's process goes in the outage, with some of what waited in its session and some not:
/// what isn't goes again, as one message, once, and adds no row.
#[test]
fn what_the_agent_didnt_have_when_it_went_is_sent_again_once() {
    run(async |cx| {
        let trek = open(cx);
        online(&trek, cx);
        let texts = ["Look at the checks.", "continue", "continue"];
        for kept in 0..=texts.len() {
            let mut claude = Claude::new(&trek, cx);
            let id = claude.id.clone();
            let mut uuids = vec![claude.crosses(&trek, cx, texts[0], false)];
            for text in &texts[1..] {
                uuids.push(claude.hears(&trek, cx, text));
            }
            claude.says(&trek, cx, offline());
            claude.says(&trek, cx, uuids[..kept].iter().map(|uuid| echo(uuid, "")));
            claude.later(&trek, cx);
            // One more is read, and not in the session's file yet.
            claude.says(&trek, cx, uuids.get(kept).map(|uuid| echo(uuid, "")));
            claude.dies(&trek, cx);
            goes_again(&trek, cx, &id).await;
            let rest = match kept == texts.len() {
                true => CONTINUE.to_string(),
                false => texts[kept..].join("\n\n"),
            };
            assert_eq!(took(&trek, cx, &id), [rest.as_str()], "it had {kept}");
            trek.send(cx, "Thanks.");
            trek.wait_done(cx, &id, RunState::Idle).await;
            assert_eq!(took(&trek, cx, &id), [rest.as_str(), "Thanks."]);
            assert_eq!(asked(&trek, cx, &id).len(), texts.len() + 1);
        }
    });
}

/// The turn the agent began by itself runs into its output limit, which Trek has it go on from at
/// once: with "continue", as it still has the message behind it. That doesn't go with the user's
/// next either.
#[test]
fn a_message_behind_a_turn_that_met_its_output_limit_isnt_sent_again() {
    run(async |cx| {
        let trek = open(cx);
        for at_once in [false, true] {
            let mut claude = Claude::new(&trek, cx);
            let text = "What is 2+3?";
            let uuid = claude.crosses(&trek, cx, text, false);
            claude.says(&trek, cx, [answers("And so on")]);
            let [_, mut end] = offline();
            end["result"] =
                json!("API Error: Claude's response exceeded the 32000 output token maximum.");
            let lines = [end, state(&uuid, "started"), init()];
            match at_once {
                true => claude.says_at_once(&trek, cx, &lines),
                false => claude.says(&trek, cx, lines),
            }
            assert_eq!(claude.prompts(), [CONTINUE], "at once: {at_once}");
            let (more, events) = claude.lines.prompt(CONTINUE);
            claude.tell(&trek, cx, events);
            let end = [echo(&uuid, text), answers("It's 5."), done("It's 5.")];
            claude.says(&trek, cx, end);
            let goes_on = [state(&more, "started"), init(), echo(&more, CONTINUE)];
            claude.says(&trek, cx, goes_on);
            claude.says(&trek, cx, [answers("That's all."), done("That's all.")]);
            trek.read(cx, |ws, _| assert!(!ws.turn_running(&claude.id)));
            trek.send(cx, "Thanks.");
            assert_eq!(claude.prompts(), ["Thanks."]);
        }
    });
}

/// The agent's process ends with a message not yet in its session, waiting or just read: in the turn
/// it had begun by itself, in one of the user's, or as it goes on to the message after the network
/// failed that turn. It goes again, once, and not with the user's next as well.
#[test]
fn a_message_that_went_with_the_agents_process_is_sent_again() {
    run(async |cx| {
        let trek = open(cx);
        let text = "What is 2+3?";
        for (own_turn, outage, read) in [
            (true, false, false),
            (true, false, true),
            (false, false, false),
            (true, true, true),
        ] {
            let case = format!("its own turn: {own_turn}, outage: {outage}, read: {read}");
            let mut claude = Claude::new(&trek, cx);
            let id = claude.id.clone();
            let uuid = match own_turn {
                true => claude.crosses(&trek, cx, text, false),
                false => {
                    let first = claude.hears(&trek, cx, "Look at the checks.");
                    claude.says(&trek, cx, [state(&first, "started"), init()]);
                    claude.says(&trek, cx, [runs("toolu_1", "sleep 12")]);
                    claude.hears(&trek, cx, text)
                }
            };
            if outage {
                claude.says(&trek, cx, offline());
                claude.says(&trek, cx, [state(&uuid, "started"), init()]);
            }
            if read {
                claude.says(&trek, cx, [echo(&uuid, text)]);
            }
            claude.dies(&trek, cx);
            trek.wait_done(cx, &id, RunState::Idle).await;
            trek.send(cx, "Thanks.");
            trek.wait_done(cx, &id, RunState::Idle).await;
            assert_eq!(took(&trek, cx, &id), [text, "Thanks."], "{case}");
            let rows = if own_turn { 2 } else { 3 };
            assert_eq!(asked(&trek, cx, &id).len(), rows, "it adds no row: {case}");
        }
    });
}

/// The agent kept the message, and its session is gone when the connection is back: the new one it
/// starts is given the conversation, with the message in it, and not "continue" alone.
#[test]
fn a_session_lost_in_an_outage_starts_again_with_the_message() {
    run(async |cx| {
        let trek = open(cx);
        online(&trek, cx);
        let mut claude = Claude::new(&trek, cx);
        let id = claude.id.clone();
        let text = "What is 2+3?";
        let uuid = claude.crosses(&trek, cx, text, false);
        claude.says(&trek, cx, offline());
        let goes_on = [state(&uuid, "started"), init(), echo(&uuid, text)];
        claude.says(&trek, cx, goes_on);
        claude.later(&trek, cx);
        claude.says(&trek, cx, offline());
        assert_eq!(unsent(&trek, cx, &id), [""; 0]);
        claude.dies(&trek, cx);
        trek.update(cx, |ws, cx| {
            let lost = trek_agents::mock::LOST_SESSION;
            (ws.store)
                .update_thread(&id, |t| t.native_id = Some(lost.into()))
                .unwrap();
            ws.reload(cx);
        });
        goes_again(&trek, cx, &id).await;
        let took = took(&trek, cx, &id);
        assert!(took.iter().any(|m| m == text), "{took:?}");
        assert_eq!(took.last().map(String::as_str), Some(CONTINUE), "{took:?}");
    });
}

/// Stop in the outage, before the agent went on to what waited or as it's on it: nothing is sent
/// again, and what the agent may not have is the user's again.
#[test]
fn stop_in_an_outage_sends_nothing_of_what_waited() {
    run(async |cx| {
        let trek = open(cx);
        online(&trek, cx);
        let texts = ["Look at the checks.", "What is 2+3?"];
        for on_it in [false, true] {
            let mut claude = Claude::new(&trek, cx);
            let id = claude.id.clone();
            let first = claude.crosses(&trek, cx, texts[0], false);
            let second = claude.hears(&trek, cx, texts[1]);
            claude.says(&trek, cx, offline());
            if on_it {
                let goes_on = [echo(&first, texts[0]), state(&second, "started"), init()];
                claude.says(&trek, cx, goes_on);
            }
            trek.update(cx, |ws, cx| ws.interrupt(&id, cx));
            assert_eq!(trek.composer_text(cx), texts.join("\n\n"));
            if on_it {
                let stopped = json!({"type":"result","subtype":"error_during_execution","is_error":true,"terminal_reason":"aborted_tools","session_id":"s"});
                claude.says(&trek, cx, [stopped]);
            }
            trek.read(cx, |ws, _| {
                assert!(ws.pause(&id).is_none() && !ws.turn_running(&id));
            });
            assert_eq!(sent_later(&claude, cx), [""; 0], "on it: {on_it}");
            // Nor does it go along with what the user writes next.
            claude.dies(&trek, cx);
            trek.update(cx, |ws, cx| ws.send_to(&id, "Thanks.".into(), vec![], cx));
            trek.wait_done(cx, &id, RunState::Idle).await;
            assert_eq!(took(&trek, cx, &id), ["Thanks."], "on it: {on_it}");
        }
    });
}

/// The user takes a message back in the transcript in the outage, or puts another in its place:
/// what they took back is never sent. One before it is theirs to send again.
#[test]
fn a_message_taken_back_in_an_outage_is_never_sent() {
    run(async |cx| {
        let trek = open(cx);
        online(&trek, cx);
        let texts = ["Look at the checks.", "What is 2+3?"];
        for (back_to, edited) in [(0, false), (1, false), (0, true), (1, true)] {
            let case = format!("back to {back_to}, edited: {edited}");
            let mut claude = Claude::new(&trek, cx);
            let id = claude.id.clone();
            claude.crosses(&trek, cx, texts[0], false);
            claude.hears(&trek, cx, texts[1]);
            claude.says(&trek, cx, offline());
            let (_, row) = asked(&trek, cx, &id)[back_to].clone();
            let instead = "What is 2+4?";
            trek.update(cx, |ws, cx| match edited {
                true => assert!(ws.edit_and_resend(&id, &row, instead.into(), vec![], false, cx)),
                false => {
                    let back = ws.rewind(&id, &row, false, cx);
                    assert_eq!(back, Some((texts[back_to].to_string(), vec![])));
                }
            });
            trek.read(cx, |ws, _| assert!(ws.pause(&id).is_none(), "{case}"));
            assert_eq!(trek.composer_text(cx), texts[..back_to].join(""), "{case}");
            if edited {
                trek.wait_done(cx, &id, RunState::Idle).await;
            }
            assert_eq!(sent_later(&claude, cx), [""; 0], "{case}");
            let left: Vec<String> = asked(&trek, cx, &id).into_iter().map(|a| a.0).collect();
            let mut stays = texts[..back_to].to_vec();
            if !edited {
                assert_eq!(left, stays, "{case}");
                let started = trek.read(cx, |ws, _| ws.live[&id].commands.is_some());
                assert!(!started, "nothing was sent: {case}");
                continue;
            }
            stays.push(instead);
            assert_eq!(left, stays, "{case}");
            let took = took(&trek, cx, &id);
            let back = |m: &&String| texts[back_to..].iter().any(|t| m.contains(t));
            assert_eq!(took.iter().find(back), None, "{case}");
            assert_eq!(took.iter().filter(|m| m.contains(instead)).count(), 1);
        }
    });
}

/// Queued behind the turn the network failed and taken off the queue in the outage: it isn't sent,
/// and what waited is.
#[test]
fn a_queued_message_removed_in_an_outage_is_never_sent() {
    run(async |cx| {
        let trek = open(cx);
        online(&trek, cx);
        let mut claude = Claude::new(&trek, cx);
        let id = claude.id.clone();
        let (text, queued) = ("What is 2+3?", "And the docs.");
        claude.crosses(&trek, cx, text, false);
        trek.update(cx, |ws, cx| {
            ws.send_as(&id, queued.into(), vec![], Some(FollowUp::Queue), cx)
        });
        claude.says(&trek, cx, offline());
        trek.update(cx, |ws, cx| {
            assert_eq!(ws.pause(&id).unwrap().queued[0].text, queued);
            ws.unqueue_for_reset(&id, 0, cx);
        });
        assert_eq!(trek.composer_text(cx), queued);
        assert_eq!(sent_later(&claude, cx), [text]);
    });
}

/// Trek opened on what it saved in `db`.
fn open_again(cx: &mut TestAppContext, db: &Path, project: &Path) -> Trek {
    let mut settings = common::settings();
    settings.user_projects.push(project.display().to_string());
    let store = Store::open(db).expect("store");
    let (ws, root, window) = common::launch(cx, store, settings);
    let trek = Trek {
        ws,
        root,
        window,
        project: project.to_path_buf(),
    };
    online(&trek, cx);
    trek.render(cx);
    trek
}

/// Trek is closed in the outage, and opened again: what the agent didn't have goes again, once,
/// and nothing does at the next start. So it does from what 0.4.83 saved, which had one message.
#[test]
fn what_waited_in_an_outage_is_sent_once_when_trek_opens_again() {
    run(async |cx| {
        let project = common::new_project("project");
        for old in [false, true] {
            let db = common::new_project("outage").join("trek.sqlite");
            let trek = open_again(cx, &db, &project);
            let mut claude = Claude::new(&trek, cx);
            let id = claude.id.clone();
            let texts = ["Look at the checks.", "continue", "continue"];
            let first = claude.crosses(&trek, cx, texts[0], false);
            let more = if old { 0 } else { 2 };
            for text in &texts[1..=more] {
                claude.hears(&trek, cx, text);
            }
            claude.says(&trek, cx, offline());
            let mut left = texts[..1].to_vec();
            if old {
                let saved = json!({
                    "message": "API Error: Connection dropped (ECONNRESET).", "resets_at": now_ms() + 5_000,
                    "scope": {"kind": "other"}, "since": now_ms(), "resume": true, "tries": 0, "offline": true,
                    "unheard": {"said": [{"text": texts[0]}], "sent": {"text": texts[0]}},
                });
                let saved: Pause = serde_json::from_value(saved).unwrap();
                trek.read(cx, |ws, _| {
                    (ws.store)
                        .update_thread(&id, |t| t.paused = Some(saved))
                        .unwrap();
                });
            } else {
                claude.says(&trek, cx, [echo(&first, texts[0])]);
                claude.later(&trek, cx);
                left = texts[1..].to_vec();
            }

            // As in a crash: nothing more is saved.
            trek.window(cx, |window, _| window.remove_window());
            drop(trek);
            let again = open_again(cx, &db, &project);
            again.update(cx, |ws, cx| ws.navigate(Route::Thread(id.clone()), cx));
            assert_eq!(unsent(&again, cx, &id), left, "of 0.4.83's: {old}");
            goes_again(&again, cx, &id).await;
            assert_eq!(took(&again, cx, &id), [left.join("\n\n")]);
            assert_eq!(asked(&again, cx, &id).len(), more + 1);

            again.window(cx, |window, _| window.remove_window());
            drop(again);
            let third = open_again(cx, &db, &project);
            third.update(cx, |ws, cx| ws.navigate(Route::Thread(id.clone()), cx));
            for _ in 0..36 {
                pass(cx, Duration::from_secs(5));
            }
            third.read(cx, |ws, _| {
                assert!(ws.pause(&id).is_none() && !ws.turn_running(&id));
            });
            assert_eq!(took(&third, cx, &id), [left.join("\n\n")], "once");
        }
    });
}

/// What's kept for `id` in case Trek closes now, as its agent may not have it, oldest first.
fn kept(trek: &Trek, cx: &TestAppContext, id: &str) -> Vec<String> {
    let rows = trek.read(cx, |ws, _| ws.store.unsent_messages().unwrap());
    let key = format!("waits:{id}");
    let row = rows.into_iter().find(|m| m.key == key);
    let waits = row.map_or(vec![], |m| {
        serde_json::from_str::<Vec<Unheard>>(&m.text).unwrap()
    });
    (waits.iter())
        .map(|m| named(&m.sent.text, &m.sent.images))
        .collect()
}

/// Claude Code on a step that takes long, with `texts` waiting behind it.
fn at_a_step(trek: &Trek, cx: &mut TestAppContext, texts: &[&str]) -> Claude {
    let mut claude = Claude::new(trek, cx);
    let text = "Look at the checks.";
    let first = claude.hears(trek, cx, text);
    let begins = [state(&first, "started"), init(), echo(&first, text)];
    claude.says(trek, cx, begins);
    claude.says(trek, cx, [runs("toolu_1", "sleep 1200")]);
    for text in texts {
        claude.hears(trek, cx, text);
    }
    claude
}

/// Trek is closed, and opened on what it saved. `crash`: it saved nothing more as it went.
fn reopened(cx: &mut TestAppContext, trek: Trek, db: &Path, crash: bool) -> Trek {
    if !crash {
        trek.update(cx, |ws, _| ws.save_unsent());
    }
    let project = trek.project.clone();
    trek.window(cx, |window, _| window.remove_window());
    drop(trek);
    open_again(cx, db, &project)
}

fn show(trek: &Trek, cx: &mut TestAppContext, id: &str) {
    trek.update(cx, |ws, cx| ws.navigate(Route::Thread(id.to_string()), cx));
    trek.render(cx);
}

/// Trek is closed, updates or crashes while messages wait behind the agent's step. At the next
/// start nothing goes by itself, however often Trek is closed again. They go with the resume, or
/// with what the user writes instead: once, in order, and said to be from before.
#[test]
fn what_waits_as_trek_closes_goes_with_the_resume_once() {
    run(async |cx| {
        let project = common::new_project("project");
        for (crash, resumes) in [(true, true), (false, true), (true, false)] {
            let case = format!("crash: {crash}, resumes: {resumes}");
            let db = common::new_project("closing").join("trek.sqlite");
            let trek = open_again(cx, &db, &project);
            let texts = ["What is 2+3?", "And 2+4?"];
            let id = at_a_step(&trek, cx, &texts).id;
            assert_eq!(kept(&trek, cx, &id), texts, "as they're sent");
            let shown = |trek: &Trek, cx: &TestAppContext| {
                let asked: Vec<String> = (asked(trek, cx, &id).into_iter())
                    .map(|(text, _)| text)
                    .collect();
                assert_eq!(asked, ["Look at the checks.", texts[0], texts[1]], "{case}");
                let last = trek.items(cx, &id).pop();
                assert!(
                    last.as_ref().is_some_and(trek_core::rewind::ends_turn),
                    "{case}: {last:?}"
                );
            };
            let again = reopened(cx, trek, &db, crash);
            show(&again, cx, &id);
            shown(&again, cx);
            pass(cx, Duration::from_secs(600));
            let again = reopened(cx, again, &db, crash);
            show(&again, cx, &id);
            shown(&again, cx);
            pass(cx, Duration::from_secs(600));
            again.read(cx, |ws, _| {
                assert!(ws.interrupted_offer(&id).is_some() && !ws.turn_running(&id));
            });
            assert_eq!(took(&again, cx, &id), [""; 0], "by itself: {case}");

            let last = match resumes {
                true => again.read(cx, |ws, _| ws.resume_message()),
                false => "Something else.".to_string(),
            };
            match resumes {
                true => again.update(cx, |ws, cx| ws.resume_interrupted(&id, cx)),
                false => _ = again.send(cx, &last),
            }
            again.wait_done(cx, &id, RunState::Idle).await;
            let sent = took(&again, cx, &id);
            let at = |text: &str| {
                assert_eq!(sent[0].matches(text).count(), 1, "{case}: {sent:?}");
                sent[0].find(text)
            };
            assert_eq!(sent.len(), 1, "{case}: {sent:?}");
            let rows = asked(&again, cx, &id);
            for text in texts {
                let rows = rows.iter().filter(|(t, _)| t == text).count();
                assert_eq!(rows, 1, "{case}: in the chat once");
            }
            assert!(at("may not have reached you") < at(texts[0]), "{sent:?}");
            assert!(at(texts[0]) < at(texts[1]) && at(texts[1]) < at(&last));
            assert_eq!(kept(&again, cx, &id), [""; 0], "{case}");
            again.send(cx, "Thanks.");
            again.wait_done(cx, &id, RunState::Idle).await;
            assert_eq!(took(&again, cx, &id)[1..], ["Thanks."], "{case}");
        }
    });
}

/// The network failed the turn, the agent went on by itself to what waited, and the user wrote
/// into that. Trek closes: what was written goes as the connection is back.
#[test]
fn a_message_that_waits_in_an_outage_as_trek_closes_isnt_lost() {
    run(async |cx| {
        let project = common::new_project("project");
        let db = common::new_project("closing").join("trek.sqlite");
        let trek = open_again(cx, &db, &project);
        let mut claude = Claude::new(&trek, cx);
        let id = claude.id.clone();
        let (one, two) = ("Look at the checks.", "What is 2+3?");
        let first = claude.crosses(&trek, cx, one, false);
        claude.says(&trek, cx, offline());
        let goes_on = [state(&first, "started"), init(), echo(&first, one)];
        claude.says(&trek, cx, goes_on);
        claude.later(&trek, cx);
        claude.says(&trek, cx, [runs("toolu_1", "sleep 1200")]);
        claude.hears(&trek, cx, two);
        let again = reopened(cx, trek, &db, true);
        show(&again, cx, &id);
        goes_again(&again, cx, &id).await;
        again.send(cx, "Thanks.");
        again.wait_done(cx, &id, RunState::Idle).await;
        let took = took(&again, cx, &id);
        assert_eq!(took.len(), 2, "{took:?}");
        assert!(took[0].contains(two) && !took[0].contains(one), "{took:?}");
        assert_eq!(took[1], "Thanks.");
    });
}

/// The user leaves the thread as it was cut off: what waited is in its message box, to send or
/// not, and goes with nothing. So it is for an agent that says only what it has read.
#[test]
fn what_waited_is_the_users_again_when_they_turn_the_resume_down() {
    run(async |cx| {
        let project = common::new_project("project");
        for (claude, on_screen) in [(true, true), (true, false), (false, true)] {
            let case = format!("claude: {claude}, on screen: {on_screen}");
            let db = common::new_project("closing").join("trek.sqlite");
            let trek = open_again(cx, &db, &project);
            let texts = ["What is 2+3?", "And 2+4?"];
            let id = match claude {
                true => at_a_step(&trek, cx, &texts).id,
                false => {
                    let id = waiting_on(&trek, cx, "mock:wait 600s stuck").await;
                    for text in texts {
                        trek.send(cx, text);
                    }
                    id
                }
            };
            let again = reopened(cx, trek, &db, true);
            if on_screen {
                show(&again, cx, &id);
                again.update(cx, |ws, cx| ws.dismiss_interrupted(&id, cx));
            } else {
                again.update(cx, |ws, cx| ws.dismiss_all_interrupted(cx));
                assert_eq!(again.composer_text(cx), "");
                show(&again, cx, &id);
            }
            assert_eq!(again.composer_text(cx), texts.join("\n\n"), "{case}");
            again.update(cx, |ws, _| ws.save_unsent());
            assert_eq!(kept(&again, cx, &id), [""; 0], "{case}");
            again.update(cx, |ws, cx| ws.send_to(&id, "Thanks.".into(), vec![], cx));
            again.wait_done(cx, &id, RunState::Idle).await;
            let took = took(&again, cx, &id);
            assert_eq!(took.last().map(String::as_str), Some("Thanks."), "{case}");
        }
    });
}

/// What another agent sends meanwhile begins a turn, and doesn't take what waited along: that's
/// the user's to send, or to have back.
#[test]
fn what_waited_doesnt_go_with_another_agents_message() {
    run(async |cx| {
        let project = common::new_project("project");
        let db = common::new_project("closing").join("trek.sqlite");
        let trek = open_again(cx, &db, &project);
        let text = "What is 2+3?";
        let id = at_a_step(&trek, cx, &[text]).id;
        let again = reopened(cx, trek, &db, true);
        let starter = again.quiet_thread(cx);
        again.update(cx, |ws, cx| {
            let started = |t: &mut trek_core::store::Thread| t.started_by = Some(starter.clone());
            ws.store.update_thread(&id, started).unwrap();
            ws.reload(cx);
            ws.send_to_thread(&starter, &id, Some("Rebase first."), None, cx)
                .expect("sent");
        });
        show(&again, cx, &id);
        again.wait_done(cx, &id, RunState::Idle).await;
        let sent = took(&again, cx, &id);
        assert!(sent.len() == 1 && sent[0].contains("Rebase first."));
        assert!(!sent[0].contains(text), "{sent:?}");
        assert_eq!(kept(&again, cx, &id), [text]);
        again.send(cx, "Thanks.");
        again.wait_done(cx, &id, RunState::Idle).await;
        let sent = took(&again, cx, &id);
        assert!(sent[1].contains(text) && sent[1].contains("Thanks."));
        assert_eq!(kept(&again, cx, &id), [""; 0]);
    });
}

/// A message is kept until the agent has it for good, shows that it's working on it, or is
/// stopped. A Stop still under way as Trek quits counts.
#[test]
fn what_the_agent_has_or_the_user_stopped_isnt_kept() {
    run(async |cx| {
        let db = common::new_project("closing").join("trek.sqlite");
        let trek = open_again(cx, &db, &common::new_project("project"));
        let text = "What is 2+3?";
        let none = [""; 0];
        let mut claude = Claude::new(&trek, cx);
        let id = claude.id.clone();
        let uuid = claude.hears(&trek, cx, text);
        claude.says(&trek, cx, [state(&uuid, "started"), init()]);
        assert_eq!(kept(&trek, cx, &id), [text], "no sign of it yet");
        claude.says(&trek, cx, [answers("It's 5.")]);
        assert_eq!(kept(&trek, cx, &id), none);

        let uuid = claude.hears(&trek, cx, text);
        claude.says(&trek, cx, [echo(&uuid, text)]);
        assert_eq!(kept(&trek, cx, &id), [text], "read, not in its session yet");
        claude.later(&trek, cx);
        assert_eq!(kept(&trek, cx, &id), none);
        claude.says(&trek, cx, [done("It's 5.")]);

        let mut claude = at_a_step(&trek, cx, &[text]);
        trek.update(cx, |ws, cx| ws.interrupt(&claude.id, cx));
        let stopped = json!({"type":"result","subtype":"error_during_execution","is_error":true,"terminal_reason":"aborted_tools","session_id":"s"});
        claude.says(&trek, cx, [stopped]);
        assert_eq!(kept(&trek, cx, &claude.id), none, "stopped");

        let (stopping, cut_off) = (at_a_step(&trek, cx, &[text]), at_a_step(&trek, cx, &[text]));
        trek.update(cx, |ws, cx| ws.interrupt(&stopping.id, cx));
        cx.quit();
        let rows = Store::open(&db).unwrap().unsent_messages().unwrap();
        let waits: Vec<&str> = (rows.iter())
            .filter_map(|m| m.key.strip_prefix("waits:"))
            .collect();
        assert_eq!(waits, [cut_off.id.as_str()]);
    });
}

/// A command is one only by itself. It goes after the rest when the process ends, and is in the
/// message box after a restart of Trek's.
#[test]
fn a_command_that_waited_stays_a_command() {
    run(async |cx| {
        let project = common::new_project("project");
        for closes in [false, true] {
            let db = common::new_project("closing").join("trek.sqlite");
            let trek = open_again(cx, &db, &project);
            let (command, text) = ("/compact", "What is 2+3?");
            let mut claude = at_a_step(&trek, cx, &[]);
            let id = claude.id.clone();
            // (Typed, it would be picked from the list first.)
            trek.update(cx, |ws, cx| ws.send_to(&id, command.into(), vec![], cx));
            assert_eq!(claude.prompts(), [command]);
            let (_, events) = claude.lines.prompt(command);
            claude.tell(&trek, cx, events);
            claude.hears(&trek, cx, text);
            if closes {
                let again = reopened(cx, trek, &db, true);
                show(&again, cx, &id);
                assert_eq!(again.composer_text(cx), command);
                again.update(cx, |ws, cx| ws.resume_interrupted(&id, cx));
                again.wait_done(cx, &id, RunState::Idle).await;
                let sent = took(&again, cx, &id).join("\n");
                assert!(sent.contains(text) && !sent.contains(command), "{sent}");
                continue;
            }
            claude.dies(&trek, cx);
            trek.wait_done(cx, &id, RunState::Idle).await;
            assert_eq!(took(&trek, cx, &id)[..1], [text]);
            let went: Vec<String> = asked(&trek, cx, &id).into_iter().map(|a| a.0).collect();
            assert_eq!(went[1..], [command, text, command], "after the rest");
            assert_eq!(trek.read(cx, |ws, _| ws.queued(&id)), 0);
        }
    });
}

/// Two messages are sent as a turn ends, and wait in the one the agent begins next. It says so of
/// the second first. The process ends: they go again in the order they were sent.
#[test]
fn messages_go_again_in_the_order_they_were_sent() {
    run(async |cx| {
        let trek = open(cx);
        let mut claude = Claude::new(&trek, cx);
        let id = claude.id.clone();
        claude.says(&trek, cx, [init(), answers("The first is in.")]);
        let mut events = claude.line(&done("The first is in."));
        let texts = ["Look at the checks.", "What is 2+3?"];
        for text in texts {
            trek.send(cx, text);
            events.extend(claude.lines.prompt(text).1);
        }
        events.extend(claude.line(&init()));
        claude.tell(&trek, cx, events);
        claude.dies(&trek, cx);
        trek.wait_done(cx, &id, RunState::Idle).await;
        assert_eq!(took(&trek, cx, &id), [texts.join("\n\n")]);
    });
}

/// The network fails the turn a message waits in, and the agent begins another by itself before
/// it goes on to the message: it waits there too, and has its row.
#[test]
fn a_message_has_its_row_in_the_next_turn_it_waits_in() {
    run(async |cx| {
        let trek = open(cx);
        online(&trek, cx);
        let mut claude = Claude::new(&trek, cx);
        let id = claude.id.clone();
        let text = "What is 2+3?";
        let uuid = claude.crosses(&trek, cx, text, false);
        claude.says(&trek, cx, [runs("toolu_1", "sleep 12")]);
        pass(cx, STEER_GRACE);
        assert_eq!(says(&trek, cx, &id), ["Waiting for sleep 12 to finish"]);
        claude.says(&trek, cx, offline());
        assert_eq!(says(&trek, cx, &id), [""; 0]);
        claude.says(&trek, cx, [init(), runs("toolu_2", "sleep 13")]);
        pass(cx, STEER_GRACE);
        assert_eq!(says(&trek, cx, &id), ["Waiting for sleep 13 to finish"]);
        claude.says(&trek, cx, [ran("toolu_2"), echo(&uuid, text)]);
        assert_eq!(says(&trek, cx, &id), [""; 0]);
        claude.later(&trek, cx);
        assert_eq!(unsent(&trek, cx, &id), [""; 0], "it has it, once");
    });
}

/// The process ends before the agent showed any sign of the turn's own message: that goes with
/// what waited behind it, first. At once if Trek starts the agent again (it says what its process
/// wrote last, too), and with the user's next if not.
#[test]
fn what_began_the_turn_goes_along_with_what_waited_behind_it() {
    run(async |cx| {
        let trek = open(cx);
        for why in [Some("Claude Code exited: assertion failed"), None] {
            let mut claude = Claude::new(&trek, cx);
            let id = claude.id.clone();
            let texts = ["Look at the checks.", "What is 2+3?"];
            for text in texts {
                claude.hears(&trek, cx, text);
            }
            let why = why.map(|e| AgentEvent::Error(e.into()));
            let restarts = why.is_some();
            let ends = why.into_iter().chain([AgentEvent::Exited]).collect();
            claude.tell(&trek, cx, ends);
            if restarts {
                trek.wait_done(cx, &id, RunState::Idle).await;
                assert_eq!(took(&trek, cx, &id), [texts.join("\n\n")]);
            }
            trek.send(cx, "Thanks.");
            trek.wait_done(cx, &id, RunState::Idle).await;
            let all = took(&trek, cx, &id).join("\n");
            assert_eq!(took(&trek, cx, &id).len(), 1 + restarts as usize);
            assert!(all.contains(&texts.join("\n\n")), "{all}");
            assert!(texts.iter().all(|t| all.matches(t).count() == 1), "{all}");
        }
    });
}

/// A message is sent as the process ends, which never took it from Trek: it goes again.
#[test]
fn a_message_the_process_never_took_goes_with_the_restart() {
    run(async |cx| {
        let trek = open(cx);
        let claude = at_a_step(&trek, cx, &[]);
        let text = "What is 2+3?";
        // Not said to wait: its lines don't have it.
        trek.send(cx, text);
        claude.dies(&trek, cx);
        trek.wait_done(cx, &claude.id, RunState::Idle).await;
        assert_eq!(took(&trek, cx, &claude.id), [text]);
    });
}

/// The thread is given to another agent, or closed, with a message waiting: as at a Stop, that
/// isn't sent again. The new agent has the conversation, and isn't told that it missed one.
#[test]
fn a_message_that_waited_doesnt_go_to_another_agent() {
    run(async |cx| {
        let trek = open(cx);
        let claude = at_a_step(&trek, cx, &["What is 2+3?"]);
        let id = claude.id.clone();
        let mock = trek.read(cx, |ws, _| ws.thread(&id).unwrap().agent.clone());
        for agent in [AgentId::Acp("cursor".into()), mock] {
            trek.update(cx, |ws, cx| {
                let main = trek_app::workspace::Scope::Main;
                let prefs = trek_app::workspace::Prefs {
                    agent,
                    model: None,
                    ..ws.prefs_in(&main)
                };
                ws.set_prefs_in(&main, prefs, cx);
            });
            assert_eq!(kept(&trek, cx, &id), [""; 0]);
        }
        trek.send(cx, "Thanks.");
        trek.wait_done(cx, &id, RunState::Idle).await;
        let took = took(&trek, cx, &id);
        assert!(took.last().unwrap().contains("Thanks."), "{took:?}");
        assert!(
            !took.iter().any(|m| m.contains("may not have reached you")),
            "{took:?}"
        );
    });
}

/// The agent meets its usage limit with messages waiting, one of which it hasn't spoken of yet, and
/// the user has the thread go on. On another account they go along with that, once. On the one it's
/// on they wait where they are, in its process.
#[test]
fn what_waited_at_a_usage_limit_goes_on_with_the_thread() {
    run(async |cx| {
        let trek = open(cx);
        let work = trek.update(cx, |ws, cx| ws.add_account(&common::mock(), cx));
        let work = work.expect("an account");
        for moves in [true, false] {
            let texts = ["What is 2+3?", "And 2+4?"];
            let mut claude = at_a_step(&trek, cx, &texts[..1]);
            let id = claude.id.clone();
            trek.send(cx, texts[1]);
            let why = "You've hit your session limit · resets 7:40pm (America/New_York)";
            let limit = json!({"type":"result","subtype":"success","is_error":true,"result":why,"session_id":"s"});
            claude.says(&trek, cx, [limit]);
            trek.read(cx, |ws, _| {
                assert!(ws.pause(&id).is_some() && !ws.turn_running(&id));
            });
            claude.sent();
            let account = moves.then(|| work.clone());
            trek.update(cx, |ws, cx| ws.continue_on_account(&id, account, cx));
            cx.run_until_parked();
            if !moves {
                let went = claude.prompts().join("\n");
                assert!(!went.is_empty() && !texts.iter().any(|t| went.contains(t)));
                assert_eq!(kept(&trek, cx, &id)[..2], texts);
                continue;
            }
            trek.wait_done(cx, &id, RunState::Idle).await;
            let sent = took(&trek, cx, &id);
            // (The new session has what was said so far, before it.)
            let note = "may not have reached you";
            assert_eq!(sent.iter().filter(|m| m.contains(note)).count(), 1);
            let (_, again) =
                (sent.last().unwrap().split_once(note)).unwrap_or_else(|| panic!("{sent:?}"));
            let at = texts.map(|t| (again.matches(t).count(), again.find(t)));
            assert!(at[0].0 == 1 && at[1].0 == 1, "{sent:?}");
            assert!(at[0].1 < at[1].1, "{sent:?}");
            assert_eq!(kept(&trek, cx, &id), [""; 0]);
        }
    });
}

/// The agent takes no notice of a Stop, and Trek ends its process: what that was sent and hadn't
/// read is stopped too, whether it had spoken of it or not, and isn't kept for a restart.
#[test]
fn what_waited_is_stopped_with_an_agent_that_takes_no_notice() {
    run(async |cx| {
        let project = common::new_project("project");
        for told in [true, false] {
            let db = common::new_project("closing").join("trek.sqlite");
            let trek = open_again(cx, &db, &project);
            let text = "What is 2+3?";
            let mut claude = at_a_step(&trek, cx, &[]);
            let id = claude.id.clone();
            match told {
                true => _ = claude.hears(&trek, cx, text),
                false => _ = trek.send(cx, text),
            }
            assert_eq!(kept(&trek, cx, &id), [text]);
            trek.update(cx, |ws, cx| ws.interrupt(&id, cx));
            let grace = trek_app::workspace::STOP_GRACE + Duration::from_secs(1);
            pass(cx, grace);
            assert!(trek.read(cx, |ws, _| !ws.turn_running(&id)));
            assert_eq!(kept(&trek, cx, &id), [""; 0], "told: {told}");
            let again = reopened(cx, trek, &db, true);
            show(&again, cx, &id);
            again.send(cx, "Thanks.");
            again.wait_done(cx, &id, RunState::Idle).await;
            assert_eq!(took(&again, cx, &id), ["Thanks."], "told: {told}");
        }
    });
}

/// So it is with a sub-agent its parent stops.
#[test]
fn what_waited_is_stopped_with_a_sub_agent() {
    run(async |cx| {
        let trek = open(cx);
        let parent = trek.quiet_thread(cx);
        let task =
            json!({"title": "Wait", "prompt": "mock:wait 600s stuck", "agent": "direct:mock"});
        trek.update(cx, |ws, cx| ws.delegate(&parent, &task, cx))
            .expect("a sub-agent");
        let child = trek.read(cx, |ws, _| ws.children(&parent)[0].id.clone());
        let tid = child.clone();
        trek.wait(cx, "its call to run", move |ws| {
            call(ws, &tid).is_some_and(|(status, _)| status == ToolStatus::Running)
        })
        .await;
        // From here on it takes no notice of anything.
        let (tx, _deaf) = async_channel::unbounded();
        let _mock = trek.update(cx, |ws, _| {
            ws.live.get_mut(&child).unwrap().commands.replace(tx)
        });
        let text = "What is 2+3?";
        trek.update(cx, |ws, cx| {
            ws.send_to(&child, text.into(), vec![], cx);
            ws.apply_events(&child, vec![AgentEvent::Waits(text.into())], cx);
        });
        assert_eq!(kept(&trek, cx, &child), [text]);
        trek.update(cx, |ws, cx| ws.cancel_task(&parent, &child, cx))
            .expect("stopped");
        pass(cx, Duration::from_secs(6));
        assert!(trek.read(cx, |ws, _| !ws.turn_running(&child)));
        assert_eq!(kept(&trek, cx, &child), [""; 0]);
        assert_eq!(
            trek.read(cx, |ws, _| said_at(ws, &child, text)),
            Some(trek.items(cx, &child).len() - 2),
            "in its chat, ahead of the stop"
        );
        trek.read(cx, |ws, _| {
            let ipc = ws.ipc.as_ref().expect("Trek's own tools");
            assert!(!ipc.user_has_written(&child), "a wait would still end");
        });
        trek.update(cx, |ws, cx| {
            ws.send_to(&child, "Thanks.".into(), vec![], cx);
        });
        trek.wait_done(cx, &child, RunState::Idle).await;
        let took = took(&trek, cx, &child);
        assert!(took.last().unwrap().contains("Thanks."), "{took:?}");
        assert!(!took.iter().any(|m| m.contains(text)), "{took:?}");
    });
}

/// What's kept of a thread's messages goes with the thread.
#[test]
fn a_deleted_thread_takes_what_waited_with_it() {
    run(async |cx| {
        let trek = open(cx);
        let gone = at_a_step(&trek, cx, &["What is 2+3?"]);
        let stays = at_a_step(&trek, cx, &["What is 2+4?"]);
        assert_eq!(kept(&trek, cx, &gone.id).len(), 1);
        trek.update(cx, |ws, cx| ws.delete_thread(&gone.id, cx));
        trek.update(cx, |ws, _| ws.save_unsent());
        let rows = trek.read(cx, |ws, _| ws.store.unsent_messages().unwrap());
        assert!(!rows.iter().any(|m| m.key.contains(&gone.id)), "{rows:?}");
        assert_eq!(kept(&trek, cx, &stays.id), ["What is 2+4?"]);
    });
}

/// Rows of what waited in `id` that can't be read, as they're kept.
fn cut_rows(trek: &Trek, cx: &TestAppContext, id: &str) -> usize {
    let rows = trek.read(cx, |ws, _| ws.store.unsent_messages().unwrap());
    let its = |m: &&trek_core::store::Unsent| m.key.ends_with(&format!("waits:{id}"));
    rows.iter().filter(its).filter(|m| m.text == CUT).count()
}

const CUT: &str = r#"[{"said":"#;

/// A thread for which such a row is kept, as Trek opens.
fn with_a_cut_row(cx: &mut TestAppContext, db: &Path) -> (Trek, String) {
    let trek = open_again(cx, db, &common::new_project("project"));
    let id = trek.quiet_thread(cx);
    let cut = trek_core::store::Unsent {
        key: format!("waits:{id}"),
        text: CUT.into(),
        images: vec![],
    };
    trek.read(cx, |ws, _| ws.store.save_unsent_messages([&cut]).unwrap());
    (reopened(cx, trek, db, true), id)
}

/// What waited and can't be read makes room for what waits there next: each stays, at every start.
#[test]
fn what_waited_and_cant_be_read_makes_room_for_what_waits_next() {
    run(async |cx| {
        let db = common::new_project("closing").join("trek.sqlite");
        let (mut trek, id) = with_a_cut_row(cx, &db);
        show(&trek, cx, &id);
        let texts = ["mock:wait 600s stuck", "What is 2+3?"];
        waiting_on(&trek, cx, texts[0]).await;
        trek.send(cx, texts[1]);
        for _ in 0..2 {
            assert_eq!(kept(&trek, cx, &id), texts[1..]);
            assert_eq!(cut_rows(&trek, cx, &id), 1);
            trek = reopened(cx, trek, &db, false);
        }
    });
}

/// And it goes with its thread.
#[test]
fn what_waited_and_cant_be_read_goes_with_its_thread() {
    run(async |cx| {
        let db = common::new_project("closing").join("trek.sqlite");
        let (trek, id) = with_a_cut_row(cx, &db);
        assert_eq!(cut_rows(&trek, cx, &id), 1);
        trek.update(cx, |ws, cx| ws.delete_thread(&id, cx));
        trek.update(cx, |ws, _| ws.save_unsent());
        assert_eq!(cut_rows(&trek, cx, &id), 0);
    });
}

/// A thread can't be read at one start and can at the next: what waited there is there again.
#[test]
fn what_waited_in_a_thread_that_cant_be_read_is_there_once_it_can() {
    run(async |cx| {
        let db = common::new_project("closing").join("trek.sqlite");
        let trek = open_again(cx, &db, &common::new_project("project"));
        let text = "What is 2+3?";
        let id = at_a_step(&trek, cx, &[text]).id;
        let disk = rusqlite::Connection::open(&db).unwrap();
        let effort: rusqlite::types::Value = disk
            .query_row("SELECT effort FROM threads WHERE id = ?1", [&id], |r| {
                r.get(0)
            })
            .unwrap();
        let set = "UPDATE threads SET effort = ?2 WHERE id = ?1";
        let damaged = rusqlite::types::Value::Blob(vec![0xff, 0]);
        disk.execute(set, rusqlite::params![id, damaged]).unwrap();
        let again = reopened(cx, trek, &db, true);
        again.update(cx, |ws, _| {
            assert!(ws.thread(&id).is_none() && ws.save_unsent());
        });
        disk.execute(set, rusqlite::params![id, effort]).unwrap();
        let again = reopened(cx, again, &db, false);
        show(&again, cx, &id);
        again.send(cx, "Thanks.");
        again.wait_done(cx, &id, RunState::Idle).await;
        let sent = took(&again, cx, &id);
        assert!(sent.len() == 1 && sent[0].contains(text), "{sent:?}");
        assert!(sent[0].contains("Thanks."), "{sent:?}");
    });
}

/// A key this Trek doesn't know, from a newer one, stays as it is beside the messages it does
/// know, and so does what it can't read of its own.
#[test]
fn whats_kept_under_a_key_trek_doesnt_know_stays() {
    run(async |cx| {
        let db = common::new_project("closing").join("trek.sqlite");
        let trek = open_again(cx, &db, &common::new_project("project"));
        let id = trek.quiet_thread(cx);
        let queued = json!({"stopped": true, "queued": [{"text": "Rebase first.", "from": {"thread": "t", "name": "Trek dev"}}]});
        let mut rows = [
            (format!("later:{id}"), r#"[{"a":1}]"#.to_string()),
            (format!("queue:{id}"), queued.to_string()),
            (format!("thread:{id}"), "half a thought".into()),
            (format!("waits:{id}"), "cut o".into()),
        ]
        .map(|(key, text)| trek_core::store::Unsent {
            key,
            text,
            images: vec!["/tmp/a.png".into()],
        });
        rows[1].images.clear();
        trek.read(cx, |ws, _| ws.store.save_unsent_messages(&rows).unwrap());
        let again = reopened(cx, trek, &db, true);
        assert!(again.update(cx, |ws, _| ws.save_unsent()));
        let mut left = again.read(cx, |ws, _| ws.store.unsent_messages().unwrap());
        left.sort_by(|a, b| a.key.cmp(&b.key));
        assert_eq!(left, rows);
    });
}

#[test]
fn another_agent_s_message_waits_for_the_step() {
    run(async |cx| {
        let trek = open(cx);
        let starter = trek.quiet_thread(cx);
        let id = trek
            .update(cx, |ws, cx| {
                let ask = serde_json::json!({ "prompt": "mock:wait 600s", "title": "Build it" });
                ws.start_agent_thread(&starter, &ask, cx)
            })
            .expect("a thread");
        let tid = id.clone();
        trek.wait(cx, "a call to run", move |ws| watching(ws, &tid))
            .await;
        trek.update(cx, |ws, cx| {
            ws.send_to_thread(&starter, &id, Some("when you get to it"), None, cx)
        })
        .expect("sent");
        pass(cx, STEER_GRACE);
        pass(cx, Duration::from_secs(10));
        trek.read(cx, |ws, _| {
            assert!(watching(ws, &id), "{:?}", call(ws, &id));
            assert!(ws.steers(&id).is_empty());
        });
    });
}

/// What an agent waits for through Trek ends as the user writes, without the grace: nothing is
/// lost by it, and the work goes on.
#[test]
fn a_wait_for_a_sub_agent_ends_at_once_and_the_sub_agent_works_on() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.send(cx, "mock:consult mock:long 600s");
        let tid = id.clone();
        trek.wait(cx, "the sub-agent to work", move |ws| {
            (ws.threads.iter())
                .any(|t| t.parent_id.as_deref() == Some(&tid) && ws.turn_running(&t.id))
        })
        .await;
        trek.send(cx, "how is it going?");
        let tid = id.clone();
        trek.wait(cx, "the message to be read", move |ws| {
            heard(ws, &tid, "how is it going?")
        })
        .await;
        trek.read(cx, |ws, _| {
            let child = (ws.threads.iter())
                .find(|t| t.parent_id.as_deref() == Some(&id))
                .unwrap();
            assert!(ws.turn_running(&child.id), "its work goes on");
            let (_, output) = call(ws, &id).unwrap();
            assert!(
                output.contains("The user has sent you a message"),
                "{output}"
            );
        });
    });
}

/// Over the Agent Client Protocol nobody says what the agent has read: a message is behind what ran
/// as it was sent, and no more.
#[test]
fn an_agent_that_never_says_what_it_read_is_waited_for_behind_what_ran() {
    run(async |cx| {
        let trek = open(cx);
        let id = waiting_on(&trek, cx, "mock:wait 600s stuck").await;
        let (tx, sent) = async_channel::unbounded();
        // (The mock's own is kept: closed, its session would end.)
        let _mock = trek.update(cx, |ws, _| {
            let t = ws.threads.iter_mut().find(|t| t.id == id).unwrap();
            t.agent = AgentId::Acp("somebody".into());
            ws.live.get_mut(&id).unwrap().commands.replace(tx)
        });
        trek.send(cx, "look at the logs first");
        pass(cx, STEER_GRACE);
        assert_eq!(
            says(&trek, cx, &id),
            ["Waiting for linear wait_for_issue TRAIL-12 to finish"]
        );
        trek.update(cx, |ws, cx| ws.steer_now(&id, cx)).unwrap();
        assert_eq!(
            says(&trek, cx, &id),
            ["Stopping linear wait_for_issue TRAIL-12"]
        );
        let sent: Vec<Command> = std::iter::from_fn(|| sent.try_recv().ok()).collect();
        assert!(matches!(sent.last(), Some(Command::ReadNow)), "{sent:?}");
        trek.update(cx, |ws, cx| {
            let call = ws.live[&id].items.iter().find_map(|i| match i {
                Item::Tool { id, .. } => Some(id.clone()),
                _ => None,
            });
            let done = AgentEvent::ToolFinished {
                id: call.unwrap(),
                output: "done".into(),
                ok: true,
            };
            let next = AgentEvent::ToolStarted {
                id: "next".into(),
                title: "Run command".into(),
                detail: "tail -f app.log".into(),
            };
            ws.apply_events(&id, vec![done, next], cx);
        });
        assert!(says(&trek, cx, &id).is_empty());
        trek.read(cx, |ws, _| {
            assert!(said_at(ws, &id, "look at the logs first").is_some());
        });
        // Sent with nothing running, there's nothing to say it waits on.
        trek.update(cx, |ws, cx| {
            let done = AgentEvent::ToolFinished {
                id: "next".into(),
                output: "done".into(),
                ok: true,
            };
            ws.apply_events(&id, vec![done], cx);
        });
        trek.send(cx, "and the config");
        assert!(trek.read(cx, |ws, _| said_at(ws, &id, "and the config").is_some()));
        pass(cx, Duration::from_secs(5));
        assert!(says(&trek, cx, &id).is_empty());
    });
}

fn row(trek: &Trek, cx: &mut TestAppContext, id: &str) -> tr::ThreadSummary {
    let (reply, mut rx) = tokio::sync::oneshot::channel();
    trek.update(cx, |ws, cx| {
        ws.remote_request(tr::HostRequest::Snapshot { reply }, cx)
    });
    cx.run_until_parked();
    let all = rx.try_recv().expect("answered").unwrap().threads;
    all.into_iter().find(|t| t.id == id).expect("listed")
}

fn act(
    trek: &Trek,
    cx: &mut TestAppContext,
    req: tr::QueueActionRequest,
) -> tr::HostResult<Option<String>> {
    let (reply, mut rx) = tokio::sync::oneshot::channel();
    trek.update(cx, |ws, cx| {
        ws.remote_request(tr::HostRequest::QueueAction { req, reply }, cx)
    });
    cx.run_until_parked();
    rx.try_recv().expect("answered")
}
