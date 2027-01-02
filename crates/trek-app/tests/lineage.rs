//! Threads an agent starts as the user's own (`start_thread`) and hands its work to (`handoff`).
//! The mock agent calls Trek over the same socket `trek-mcp orchestrate` uses
//! (`mock:start-thread`, `mock:handoff`); other tests call the tools directly. And the same tools
//! on the user's other threads: which are in reach, and messages between agents there.

mod common;

use common::{Trek, mock, open, run};
use gpui_kit::TestAppContext;
use serde_json::json;
use std::cell::RefCell;
use std::rc::Rc;
use trek_app::workspace::{Route, ThreadState, UndoAction, WorkspaceEvent};
use trek_core::lineage::{self, Link};
use trek_core::settings::OtherThreads;
use trek_core::store::Item;
use trek_core::{HandHolding, RunState, ThreadSource};

/// The threads `caller`'s agent started or handed off to, oldest first.
fn started(trek: &Trek, cx: &TestAppContext, caller: &str) -> Vec<String> {
    trek.read(cx, |ws, _| {
        ws.started_threads(caller)
            .into_iter()
            .map(|t| t.id.clone())
            .collect()
    })
}

fn state(trek: &Trek, cx: &TestAppContext, id: &str) -> ThreadState {
    trek.read(cx, |ws, _| ws.thread_state(id))
}

async fn wait_state(trek: &Trek, cx: &mut TestAppContext, id: &str, want: ThreadState) {
    let id = id.to_string();
    trek.wait(cx, &format!("the thread to be {want:?}"), move |ws| {
        ws.thread_state(&id) == want
    })
    .await;
}

/// The lineage rows in `id`'s transcript: (link, thread).
fn links(trek: &Trek, cx: &TestAppContext, id: &str) -> Vec<(Link, String)> {
    trek.items(cx, id)
        .into_iter()
        .filter_map(|i| match i {
            Item::Tool { id, .. } => lineage::of_row(&id).map(|(l, t)| (l, t.to_string())),
            _ => None,
        })
        .collect()
}

/// Toasts and alerts seen so far: (message, its button).
type Notices = Rc<RefCell<Vec<(String, Option<String>)>>>;

/// Every event the workspace raises from now on that's a toast or an alert.
fn notices(trek: &Trek, cx: &mut TestAppContext) -> Notices {
    let seen = Rc::new(RefCell::new(vec![]));
    let sink = seen.clone();
    cx.update(|cx| {
        cx.subscribe(&trek.ws, move |_, event: &WorkspaceEvent, _| match event {
            WorkspaceEvent::Attention {
                message, button, ..
            } => sink
                .borrow_mut()
                .push((message.to_string(), button.clone())),
            WorkspaceEvent::Toast { message, undo } => sink
                .borrow_mut()
                .push((message.clone(), undo.as_ref().map(|u| format!("{u:?}")))),
            _ => {}
        })
        .detach()
    });
    seen
}

/// A thread in the project made straight in the store, shaped by `f`, as an earlier run left it.
fn stored_thread(
    trek: &Trek,
    cx: &mut TestAppContext,
    f: impl FnOnce(&mut trek_core::store::Thread),
) -> String {
    trek.update(cx, |ws, cx| {
        let mut t = ws
            .store
            .create_thread(
                Some(&trek.project),
                mock(),
                None,
                trek_core::Effort::Medium,
                HandHolding::Auto,
            )
            .expect("thread");
        f(&mut t);
        ws.store.save_thread(&t).expect("save");
        ws.reload(cx);
        t.id
    })
}

#[test]
fn an_agent_starts_a_thread_of_the_users_own() {
    run(async |cx| {
        let trek = open(cx);
        let seen = notices(&trek, cx);
        let id = trek.send(cx, "mock:start-thread explain the startup");
        trek.wait_done(cx, &id, RunState::Idle).await;
        let kids = started(&trek, cx, &id);
        assert_eq!(kids.len(), 1, "one thread");
        let new = &kids[0];
        let (t, caller) = trek.read(cx, |ws, _| {
            (
                ws.thread(new).cloned().unwrap(),
                ws.thread(&id).cloned().unwrap(),
            )
        });
        assert_eq!(
            (
                t.started_by.as_deref(),
                t.parent_id.as_deref(),
                t.title.as_str()
            ),
            (Some(id.as_str()), None, "Speed up the slow tests")
        );
        assert_eq!(
            (t.agent.clone(), t.model.as_deref(), t.source),
            (mock(), Some("mock-swift"), ThreadSource::Trek)
        );
        assert_eq!(
            t.hand_holding, caller.hand_holding,
            "no more access than the thread that started it"
        );
        assert_eq!(
            t.cwd.as_deref(),
            Some(trek.project.as_path()),
            "in the same project"
        );
        // A thread like any other: in the sidebar, not under its starter.
        let listed: Vec<String> = trek.read(cx, |ws, _| {
            ws.sections()
                .into_iter()
                .flat_map(|(_, ts)| ts.into_iter().map(|t| t.id.clone()))
                .collect()
        });
        assert!(listed.contains(new) && listed.contains(&id), "{listed:?}");
        // The user stays where they were.
        assert_eq!(trek.thread_id(cx), id);
        // Both transcripts link the two; the starter's row stands for the call.
        assert_eq!(links(&trek, cx, &id), [(Link::Started, new.clone())]);
        assert!(
            trek.rows(cx)
                .iter()
                .any(|r| r.starts_with("lineage: Started thread: Speed up the slow tests")),
            "{:?}",
            trek.rows(cx)
        );
        assert!(
            !trek.rows(cx).iter().any(|r| r.contains("group")),
            "the call has no row of its own: {:?}",
            trek.rows(cx)
        );
        assert_eq!(links(&trek, cx, new), [(Link::StartedBy, id.clone())]);
        let asked = trek
            .items(cx, new)
            .into_iter()
            .find_map(|i| {
                if let Item::User { text, .. } = i {
                    Some(text)
                } else {
                    None
                }
            })
            .unwrap();
        assert_eq!(
            asked, "explain the startup",
            "its first message is the prompt as given"
        );
        // It runs, and when it's done the user hears so, with a way to it.
        wait_state(&trek, cx, new, ThreadState::Finished).await;
        trek.wait_done(cx, new, RunState::Idle).await;
        assert!(trek.answers(cx, new).contains("How the app starts"));
        let alert = seen
            .borrow()
            .iter()
            .find(|(m, _)| m.starts_with("Thread completed"))
            .cloned();
        assert_eq!(
            alert,
            Some((
                "Thread completed · Speed up the slow tests".into(),
                Some("Open thread".into())
            )),
            "{:?}",
            seen.borrow()
        );
        // The starter's agent can follow it.
        let status = trek.read(cx, |ws, _| ws.thread_status(&id, new)).unwrap();
        assert_eq!(
            (status["status"].as_str(), status["title"].as_str()),
            (Some("finished"), Some("Speed up the slow tests"))
        );
        assert!(
            status["preview"]
                .as_str()
                .unwrap()
                .contains("How the app starts")
        );
        let read = trek.read(cx, |ws, _| ws.read_thread(&id, new)).unwrap();
        assert!(read["answer"].as_str().unwrap().contains("```rust"));
        let list = list_of(&trek, cx, &id, json!({}));
        assert_eq!(list["threads"][0]["id"].as_str(), Some(new.as_str()));
        assert_eq!(list["threads"][0]["status"], "finished");
        assert_eq!(list["link"], "trek://thread/<id>", "a link that opens it");
        assert!(list.get("projects").is_none(), "only when asked for");
        let list = list_of(&trek, cx, &id, json!({ "projects": true }));
        assert_eq!(list["projects"].as_array().map(Vec::len), Some(1));
        assert_eq!(list["this_thread"]["can_start_threads"], true);
    });
}

#[test]
fn an_agent_waits_for_a_thread_it_started_and_reads_its_answer() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.send(cx, "mock:start-thread-wait mock:long 1s");
        trek.wait_done(cx, &id, RunState::Idle).await;
        let new = started(&trek, cx, &id).pop().expect("a thread");
        assert_eq!(state(&trek, cx, &new), ThreadState::Finished);
        assert!(
            trek.answers(cx, &id)
                .contains("The thread is finished: The full suite passed"),
            "{}",
            trek.answers(cx, &id)
        );
    });
}

#[test]
fn a_handoff_moves_the_work_and_the_user_to_a_fresh_thread() {
    run(async |cx| {
        let trek = open(cx);
        let seen = notices(&trek, cx);
        // The screen may have moved on to the new thread by the time `send` looks.
        trek.send(cx, "mock:handoff Run the tests.");
        trek.wait(cx, "the handoff", |ws| {
            ws.threads.iter().any(|t| t.continued_from.is_some())
        })
        .await;
        let id = trek
            .read(cx, |ws, _| {
                ws.threads.iter().find_map(|t| t.continued_from.clone())
            })
            .unwrap();
        trek.wait_done(cx, &id, RunState::Idle).await;
        let new = started(&trek, cx, &id).pop().expect("a new thread");
        let (t, old) = trek.read(cx, |ws, _| {
            (
                ws.thread(&new).cloned().unwrap(),
                ws.thread(&id).cloned().unwrap(),
            )
        });
        assert_eq!(
            (
                t.continued_from.as_deref(),
                t.started_by.as_deref(),
                t.title.as_str()
            ),
            (Some(id.as_str()), None, "Finish the parser refactor")
        );
        assert_eq!(
            (t.cwd.clone(), t.worktree.clone(), t.hand_holding),
            (old.cwd.clone(), old.worktree.clone(), old.hand_holding),
            "the same folder and access"
        );
        // The user was looking at the old thread: they follow the work.
        assert_eq!(trek.thread_id(cx), new);
        assert_eq!(links(&trek, cx, &id), [(Link::ContinuedIn, new.clone())]);
        assert_eq!(links(&trek, cx, &new), [(Link::ContinuedFrom, id.clone())]);
        assert!(
            trek.rows(cx)[0].starts_with("lineage: Continued from: "),
            "{:?}",
            trek.rows(cx)
        );
        let brief = trek
            .items(cx, &new)
            .into_iter()
            .find_map(|i| {
                if let Item::User { text, .. } = i {
                    Some(text)
                } else {
                    None
                }
            })
            .unwrap();
        assert!(
            brief.contains("taking over from another thread")
                && brief.contains("<brief>\nGoal: refactor the request parser")
                && brief.contains("Next: Run the tests.\n</brief>"),
            "{brief}"
        );
        // And where the old thread's whole transcript is, to search for anything exact.
        let log = trek_core::paths::transcripts_dir().join(format!("{id}.log"));
        assert!(
            brief.contains(&format!(
                "That thread's whole conversation is in its transcript at \"{}\"",
                log.display()
            )) && brief.contains(&format!("transcript_search with thread \"{id}\"")),
            "{brief}"
        );
        assert!(
            std::fs::read_to_string(&log)
                .unwrap()
                .contains("mock:handoff Run the tests."),
            "the log has the old thread's messages"
        );
        trek.wait_done(cx, &new, RunState::Idle).await;
        // The old thread's agent is told to stop there, and it did.
        assert!(
            trek.answers(cx, &id)
                .ends_with("Handed off: the work goes on in the new thread."),
            "{}",
            trek.answers(cx, &id)
        );
        // Its turn ending is no news: the work went on elsewhere. Nor is it unread: the user saw
        // it hand off, and its last words are the agent's own.
        assert!(
            !seen.borrow().iter().any(|(m, _)| m.starts_with("Finished")),
            "{:?}",
            seen.borrow()
        );
        assert!(
            !trek.read(cx, |ws, _| ws.thread(&id).unwrap().is_unseen()),
            "the old thread is read"
        );
        // A handoff's thread wakes nobody: the thread it continues is done.
        assert!(!trek.items(cx, &id).iter().any(
            |i| matches!(i, Item::User { text, .. } if trek_core::orchestrate::is_wake(text))
        ));
        // Back in the old thread, the row says where the work went.
        trek.update(cx, |ws, cx| ws.navigate(Route::Thread(id.clone()), cx));
        assert!(
            trek.rows(cx)
                .iter()
                .any(|r| r.starts_with("lineage: Continued in: Finish the parser refactor")),
            "{:?}",
            trek.rows(cx)
        );
        // One handoff a request: a second says where the first went.
        let again = trek
            .update(cx, |ws, cx| {
                ws.handoff(&id, &json!({ "brief": "more" }), cx)
            })
            .unwrap_err();
        assert!(
            again.contains("already handed off") && again.contains(&new),
            "{again}"
        );
    });
}

#[test]
fn a_handoff_the_user_isnt_looking_at_leaves_them_where_they_are() {
    run(async |cx| {
        let trek = open(cx);
        let seen = notices(&trek, cx);
        let away = trek.quiet_thread(cx);
        let here = trek.quiet_thread(cx);
        let new = trek
            .update(cx, |ws, cx| {
                ws.handoff(&away, &json!({ "brief": "Goal: x. Next: y." }), cx)
            })
            .unwrap();
        assert_eq!(trek.thread_id(cx), here, "no focus stolen");
        let toast = seen
            .borrow()
            .iter()
            .find(|(m, _)| m.starts_with("Handed off"))
            .cloned()
            .expect("a toast");
        assert_eq!(
            toast.1,
            Some(format!("{:?}", UndoAction::OpenThread(new.clone())))
        );
        // Its button opens the thread.
        trek.update(cx, |ws, cx| {
            ws.undo(UndoAction::OpenThread(new.clone()), cx)
        });
        assert_eq!(trek.thread_id(cx), new);
        trek.wait_done(cx, &new, RunState::Idle).await;
    });
}

#[test]
fn thread_tools_reach_only_threads_the_agent_started() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.quiet_thread(cx);
        let other = trek.quiet_thread(cx);
        let new = trek
            .update(cx, |ws, cx| {
                ws.start_agent_thread(
                    &id,
                    &json!({ "prompt": "mock:long 30s", "title": "Long one" }),
                    cx,
                )
            })
            .unwrap();
        wait_state(&trek, cx, &new, ThreadState::Working).await;
        // Another thread's agent can't see it, nor message it.
        assert!(
            trek.read(cx, |ws, _| ws.thread_status(&other, &new))
                .unwrap_err()
                .contains("didn't start")
        );
        assert!(
            trek.read(cx, |ws, _| ws.read_thread(&other, &new))
                .unwrap_err()
                .contains("didn't start")
        );
        assert!(
            trek.update(cx, |ws, cx| ws.send_to_thread(
                &other,
                &new,
                Some("hi"),
                None,
                cx
            ))
            .unwrap_err()
            .contains("didn't start")
        );
        // Nor can the starter reach a thread of the user's it didn't start.
        assert!(
            trek.update(cx, |ws, cx| ws.send_to_thread(
                &id,
                &other,
                Some("hi"),
                None,
                cx
            ))
            .unwrap_err()
            .contains("didn't start")
        );
        // While it works, a follow-up can wait for its turn to end.
        let sent = trek
            .update(cx, |ws, cx| {
                ws.send_to_thread(&id, &new, Some("and then the docs"), Some("after_turn"), cx)
            })
            .unwrap();
        assert!(sent["note"].as_str().unwrap().contains("waits"), "{sent}");
        assert_eq!(trek.read(cx, |ws, _| ws.queued(&new)), 1);
        let status = trek.read(cx, |ws, _| ws.thread_status(&id, &new)).unwrap();
        assert_eq!(status["status"], "working");
        assert!(
            trek.read(cx, |ws, _| ws.read_thread(&id, &new)).unwrap()["note"]
                .as_str()
                .unwrap()
                .contains("wait true")
        );
        // A thread Trek imported never takes one, whoever's it seems to be.
        trek.update(cx, |ws, cx| ws.interrupt(&new, cx));
        trek.wait_done(cx, &new, RunState::Idle).await;
        let n = new.clone();
        trek.update(cx, |ws, cx| {
            let _ = ws
                .store
                .update_thread(&n, |t| t.imported_title = Some("Long one".into()));
            ws.reload(cx);
        });
        let refused = trek
            .update(cx, |ws, cx| {
                ws.send_to_thread(&id, &new, Some("hi"), None, cx)
            })
            .unwrap_err();
        assert!(refused.contains("only the user can write"), "{refused}");
        // Nor over an approval only the user can give: the message would answer it.
        let asking = trek
            .update(cx, |ws, cx| {
                ws.start_agent_thread(&id, &json!({ "prompt": "permission" }), cx)
            })
            .unwrap();
        trek.wait_needs_you(cx, &asking).await;
        assert_eq!(state(&trek, cx, &asking), ThreadState::NeedsApproval);
        assert!(
            trek.update(cx, |ws, cx| ws.send_to_thread(
                &id,
                &asking,
                Some("yes"),
                None,
                cx
            ))
            .unwrap_err()
            .contains("only they can answer")
        );
        trek.update(cx, |ws, cx| ws.interrupt(&asking, cx));
    });
}

#[test]
fn threads_an_agent_starts_never_get_more_access_than_it_has() {
    run(async |cx| {
        let trek = open(cx);
        let id = stored_thread(&trek, cx, |t| t.hand_holding = HandHolding::Supervised);
        trek.update(cx, |ws, cx| ws.navigate(Route::Thread(id.clone()), cx));
        trek.update(cx, |ws, _| {
            ws.live.entry(id.clone()).or_default().plan = true
        });
        let new = trek
            .update(cx, |ws, cx| {
                ws.start_agent_thread(&id, &json!({ "prompt": "plan" }), cx)
            })
            .unwrap();
        let t = trek.read(cx, |ws, _| ws.thread(&new).cloned().unwrap());
        assert_eq!(t.hand_holding, HandHolding::Supervised);
        assert!(
            trek.read(cx, |ws, _| ws.live[&new].plan),
            "planning, it plans too"
        );
        let free = stored_thread(&trek, cx, |t| t.hand_holding = HandHolding::FullAccess);
        let new = trek
            .update(cx, |ws, cx| {
                ws.start_agent_thread(&free, &json!({ "prompt": "hi" }), cx)
            })
            .unwrap();
        assert_eq!(
            trek.read(cx, |ws, _| ws.thread(&new).map(|t| t.hand_holding)),
            Some(HandHolding::FullAccess),
            "full access only from full access"
        );
        // Sub-agents and side chats start none.
        let kid = stored_thread(&trek, cx, |t| t.parent_id = Some(id.clone()));
        assert!(
            trek.update(cx, |ws, cx| ws.start_agent_thread(
                &kid,
                &json!({ "prompt": "hi" }),
                cx
            ))
            .unwrap_err()
            .contains("sub-agent")
        );
        assert!(
            trek.update(cx, |ws, cx| ws.handoff(&kid, &json!({ "brief": "hi" }), cx))
                .unwrap_err()
                .contains("sub-agent")
        );
        // What it's asked is checked.
        assert!(
            trek.update(cx, |ws, cx| ws.start_agent_thread(&id, &json!({}), cx))
                .unwrap_err()
                .contains("needs a prompt")
        );
        assert!(
            trek.update(cx, |ws, cx| ws.handoff(&id, &json!({}), cx))
                .unwrap_err()
                .contains("needs a brief")
        );
        assert!(
            trek.update(cx, |ws, cx| ws.start_agent_thread(
                &id,
                &json!({ "prompt": "x", "project": "nowhere" }),
                cx
            ))
            .unwrap_err()
            .contains("knows no project")
        );
        assert!(
            trek.update(cx, |ws, cx| ws.start_agent_thread(
                &id,
                &json!({ "prompt": "x", "worktree": true }),
                cx
            ))
            .unwrap_err()
            .contains("isn't a git repository")
        );
        assert!(
            trek.update(cx, |ws, cx| ws.start_agent_thread(
                &id,
                &json!({ "prompt": "x", "agent": "nope" }),
                cx
            ))
            .unwrap_err()
            .contains("can't run “nope”")
        );
    });
}

#[test]
fn chains_of_started_threads_go_three_deep_and_no_further() {
    run(async |cx| {
        let trek = open(cx);
        let top = trek.quiet_thread(cx);
        let one = stored_thread(&trek, cx, |t| t.started_by = Some(top.clone()));
        let two = stored_thread(&trek, cx, |t| t.started_by = Some(one.clone()));
        let three = stored_thread(&trek, cx, |t| t.started_by = Some(two.clone()));
        assert_eq!(
            trek.read(cx, |ws, _| [&top, &one, &two, &three]
                .map(|t| ws.lineage_depth(t))),
            [0, 1, 2, 3]
        );
        let err = trek
            .update(cx, |ws, cx| {
                ws.start_agent_thread(&three, &json!({ "prompt": "hi" }), cx)
            })
            .unwrap_err();
        assert!(err.contains("3 levels down"), "{err}");
        assert_eq!(
            list_of(&trek, cx, &three, json!({}))["this_thread"]["can_start_threads"],
            false
        );
        let fourth = trek
            .update(cx, |ws, cx| {
                ws.start_agent_thread(&two, &json!({ "prompt": "hi" }), cx)
            })
            .expect("one level up there's room");
        assert_eq!(trek.read(cx, |ws, _| ws.lineage_depth(&fourth)), 3);
        // A handoff keeps its place in the chain: it's the same work going on.
        let next = trek
            .update(cx, |ws, cx| {
                ws.handoff(&three, &json!({ "brief": "Goal: x." }), cx)
            })
            .unwrap();
        assert_eq!(
            trek.read(cx, |ws, _| (
                ws.lineage_depth(&next),
                ws.thread(&next).and_then(|t| t.started_by.clone())
            )),
            (3, Some(two.clone()))
        );
        // And the thread that started the work follows its continuation too.
        assert!(started(&trek, cx, &two).contains(&next));
        trek.wait_done(cx, &fourth, RunState::Idle).await;
        trek.wait_done(cx, &next, RunState::Idle).await;
        // The handoff's thread, though the thread that started the work follows it, wakes no one.
        let t2 = two.clone();
        trek.wait(cx, "the wake-up for the thread `two` started", move |ws| {
            wakes_in(ws, &t2) == 1
        })
        .await;
        assert_eq!(
            trek.read(cx, |ws, _| wakes_in(ws, &two)),
            1,
            "only `fourth`'s"
        );
    });
}

#[test]
fn a_thread_runs_at_most_eight_threads_it_started_at_once() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.quiet_thread(cx);
        let start = |trek: &Trek, cx: &mut TestAppContext| {
            trek.update(cx, |ws, cx| {
                ws.start_agent_thread(&id, &json!({ "prompt": "mock:long 30s" }), cx)
            })
        };
        for _ in 0..lineage::MAX_RUNNING {
            start(&trek, cx).expect("room for it");
        }
        let err = start(&trek, cx).unwrap_err();
        assert!(err.contains("8 threads it started at work"), "{err}");
        // One finishes: there's room again.
        let first = started(&trek, cx, &id)[0].clone();
        trek.update(cx, |ws, cx| ws.interrupt(&first, cx));
        trek.wait_done(cx, &first, RunState::Idle).await;
        start(&trek, cx).expect("room again");
        for t in started(&trek, cx, &id) {
            trek.update(cx, |ws, cx| ws.interrupt(&t, cx));
        }
        let tid = id.clone();
        trek.wait(cx, "every thread to stop", move |ws| {
            ws.started_threads(&tid)
                .iter()
                .all(|t| ws.thread_state(&t.id) != ThreadState::Working)
        })
        .await;
    });
}

#[test]
fn an_agent_starts_at_most_sixteen_threads_a_request_and_hands_off_three_times_in_a_row() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.quiet_thread(cx);
        // Threads it started earlier that are done by now: they still count until the user speaks.
        for _ in 0..lineage::MAX_PER_REQUEST {
            stored_thread(&trek, cx, |t| t.started_by = Some(id.clone()));
        }
        let err = trek
            .update(cx, |ws, cx| {
                ws.start_agent_thread(&id, &json!({ "prompt": "hi" }), cx)
            })
            .unwrap_err();
        assert!(
            err.contains("16 threads since the user's last message"),
            "{err}"
        );
        // Handed on three times with no word from the user: the fourth is refused.
        let a = trek.quiet_thread(cx);
        let b = stored_thread(&trek, cx, |t| t.continued_from = Some(a.clone()));
        let c = stored_thread(&trek, cx, |t| t.continued_from = Some(b.clone()));
        let d = stored_thread(&trek, cx, |t| t.continued_from = Some(c.clone()));
        let err = trek
            .update(cx, |ws, cx| ws.handoff(&d, &json!({ "brief": "x" }), cx))
            .unwrap_err();
        assert!(err.contains("3 times in a row"), "{err}");
        // The user saying something in between starts the count again.
        trek.update(cx, |ws, _| {
            let live = ws.live.entry(c.clone()).or_default();
            live.loaded = true;
            for text in ["the brief", "and also this"] {
                live.items.push(Item::User {
                    text: text.into(),
                    images: vec![],
                    at: Some(1),
                    resume: None,
                    aside: false,
                });
            }
        });
        let next = trek
            .update(cx, |ws, cx| ws.handoff(&d, &json!({ "brief": "x" }), cx))
            .expect("allowed again");
        trek.wait_done(cx, &next, RunState::Idle).await;
    });
}

#[test]
fn an_agent_starts_a_thread_in_a_worktree_or_another_project() {
    run(async |cx| {
        let trek = open(cx);
        common::make_repo(&trek, cx);
        let id = trek.send(cx, "mock:start-worktree-thread explain the startup");
        trek.wait_done(cx, &id, RunState::Idle).await;
        let new = started(&trek, cx, &id).pop().expect("a thread");
        trek.wait_done(cx, &new, RunState::Idle).await;
        let t = trek.read(cx, |ws, _| ws.thread(&new).cloned().unwrap());
        let wt = t.worktree.clone().expect("a worktree of its own");
        assert!(
            wt.branch.contains("speed-up-the-slow-tests"),
            "named after its title: {}",
            wt.branch
        );
        assert_eq!(t.cwd.as_deref(), Some(wt.path.as_path()));
        assert!(wt.path.exists(), "made for real");
        assert!(trek.answers(cx, &new).contains("How the app starts"));
        // Another project Trek knows, by name.
        let elsewhere = common::new_project("elsewhere");
        let name = elsewhere.file_name().unwrap().to_string_lossy().to_string();
        trek.update(cx, |ws, cx| {
            ws.store.ensure_project(&elsewhere).unwrap();
            ws.reload(cx);
        });
        let there = trek
            .update(cx, |ws, cx| {
                ws.start_agent_thread(&id, &json!({ "prompt": "hi", "project": name }), cx)
            })
            .unwrap();
        assert_eq!(
            trek.read(cx, |ws, _| ws.thread(&there).and_then(|t| t.cwd.clone())),
            Some(elsewhere)
        );
        trek.wait_done(cx, &there, RunState::Idle).await;
    });
}

#[test]
fn a_lead_with_two_hundred_threads_sees_what_is_going_on() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.quiet_thread(cx);
        let now = trek_core::store::now_ms();
        let hour = 60 * 60 * 1000;
        let mut add = |n: i64, state: RunState| {
            trek.update(cx, |ws, _| {
                let mut t = ws
                    .store
                    .create_thread(
                        Some(&trek.project),
                        mock(),
                        None,
                        trek_core::Effort::Medium,
                        HandHolding::Auto,
                    )
                    .expect("thread");
                t.started_by = Some(id.clone());
                t.title = format!("Job {n}: tidy the request parser");
                t.run_state = state;
                t.created_at = now - (201 - n) * hour;
                t.updated_at = t.created_at;
                ws.store.save_thread(&t).expect("save");
            })
        };
        // The oldest of them waits on the user; two failed, one of those long ago.
        add(1, RunState::NeedsYou);
        add(2, RunState::Failed);
        for n in 3..=199 {
            add(n, RunState::Idle);
        }
        add(200, RunState::Failed);
        trek.update(cx, |ws, cx| ws.reload(cx));
        let sub_agent = stored_thread(&trek, cx, |t| {
            t.parent_id = Some(id.clone());
            t.title = "Check the parser's tests".into();
            t.run_state = RunState::NeedsYou;
        });

        let jobs = |v: &serde_json::Value| -> Vec<String> {
            let rows = v["threads"].as_array().unwrap();
            rows.iter()
                .map(|t| {
                    let title = t["title"].as_str().unwrap();
                    title.split(':').next().unwrap().to_string()
                })
                .collect()
        };
        let usual = list_of(&trek, cx, &id, json!({}));
        assert_eq!(
            jobs(&usual),
            [
                "Check the parser's tests",
                "Job 1",
                "Job 200",
                "Job 199",
                "Job 198",
                "Job 197"
            ],
            "waiting on the user, failed lately, then the last to finish"
        );
        assert_eq!(usual["threads"][0]["id"], json!(sub_agent));
        assert_eq!(usual["threads"][0]["sub_agent"], true);
        assert_eq!(usual["threads"][0]["status"], "waiting_for_approval");
        assert_eq!(
            usual["counts"],
            json!({ "working": 0, "waiting": 1, "paused": 0, "interrupted": 0, "failed": 2, "finished": 197 })
        );
        assert_eq!(usual["not_listed"], 195);
        assert!(usual.to_string().len() < 2_500, "{usual}");

        // The rest, asked for.
        let failed = list_of(&trek, cx, &id, json!({ "status": "failed" }));
        assert_eq!(jobs(&failed), ["Job 200", "Job 2"]);
        assert!(failed.get("not_listed").is_none());
        let finished = list_of(&trek, cx, &id, json!({ "status": "finished" }));
        assert_eq!(jobs(&finished).len(), lineage::LIST_USUAL);
        assert_eq!(finished["not_listed"], 197 - lineage::LIST_USUAL);
        let more = list_of(&trek, cx, &id, json!({ "limit": 20 }));
        assert_eq!(jobs(&more).len(), 20);
        assert_eq!(jobs(&more)[..6], jobs(&usual)[..]);
        let all = list_of(&trek, cx, &id, json!({ "status": "all", "limit": 1000 }));
        assert_eq!(jobs(&all).len(), lineage::LIST_MOST);
        assert_eq!(all["not_listed"], 1);
        assert_eq!(all["note"], "More match: narrow it with find.");
        let found = list_of(&trek, cx, &id, json!({ "find": "PARSER 123" }));
        assert_eq!(jobs(&found), ["Job 123"]);
        assert_eq!(
            jobs(&list_of(&trek, cx, &id, json!({ "find": "no such job" }))).len(),
            0
        );
        let err = trek
            .read(cx, |ws, _| {
                ws.list_threads(&id, &json!({ "status": "done" }))
            })
            .unwrap_err();
        assert!(err.contains("finished"), "{err}");
        // Its own words with "live" don't bring back what ended long ago.
        let live = list_of(&trek, cx, &id, json!({ "status": "live", "find": "job 1" }));
        assert_eq!(jobs(&live), ["Job 1", "Job 199", "Job 198", "Job 197"]);
        assert!(live["threads"][0]["since"].is_string(), "{live}");
        assert_eq!(live["threads"][1]["ended"], "2h");
        // What it doesn't list are others with those words, not every other thread.
        let live = list_of(
            &trek,
            cx,
            &id,
            json!({ "status": "live", "find": "job 123" }),
        );
        assert_eq!(jobs(&live), ["Job 123"]);
        assert!(live.get("not_listed").is_none(), "{live}");
    });
}

/// What `list_threads` answers `id`'s agent.
fn list_of(
    trek: &Trek,
    cx: &TestAppContext,
    id: &str,
    asked: serde_json::Value,
) -> serde_json::Value {
    trek.read(cx, |ws, _| ws.list_threads(id, &asked)).unwrap()
}

/// How many threads `id` started count as at work, as `list_threads` tells its agent.
fn at_work(trek: &Trek, cx: &TestAppContext, id: &str) -> u64 {
    list_of(trek, cx, id, json!({}))["this_thread"]["working"]
        .as_u64()
        .unwrap()
}

/// A thread in a worktree of its own that `mock:start-worktree-thread` started with `prompt`:
/// (the thread that started it, the thread).
async fn worktree_thread(trek: &Trek, cx: &mut TestAppContext, prompt: &str) -> (String, String) {
    common::make_repo(trek, cx);
    let id = trek.send(cx, &format!("mock:start-worktree-thread {prompt}"));
    trek.wait_done(cx, &id, RunState::Idle).await;
    let new = started(trek, cx, &id).pop().expect("a thread");
    (id, new)
}

fn remove_worktree(trek: &Trek, cx: &TestAppContext, id: &str) {
    let wt = trek
        .read(cx, |ws, _| ws.thread(id).and_then(|t| t.worktree.clone()))
        .expect("a worktree of its own");
    std::fs::remove_dir_all(&wt.path).expect("remove the worktree");
}

/// A thread whose worktree folder is gone (its branch merged, the folder cleaned up) can't run
/// until the user brings the folder back: a message its starter sends it is refused rather than
/// held for good, and it doesn't count as at work.
#[test]
fn a_message_to_a_thread_whose_worktree_is_gone_is_refused() {
    run(async |cx| {
        let trek = open(cx);
        let (id, new) = worktree_thread(&trek, cx, "explain the startup").await;
        wait_state(&trek, cx, &new, ThreadState::Finished).await;
        remove_worktree(&trek, cx, &new);
        let err = trek
            .update(cx, |ws, cx| {
                ws.send_to_thread(&id, &new, Some("Stop here: it's merged."), None, cx)
            })
            .unwrap_err();
        assert!(err.contains("worktree folder is gone"), "{err}");
        cx.run_until_parked();
        assert_eq!(state(&trek, cx, &new), ThreadState::Finished);
        assert_eq!(at_work(&trek, cx, &id), 0);
        let status = trek.read(cx, |ws, _| ws.thread_status(&id, &new)).unwrap();
        assert_eq!(status["status"], "finished", "{status}");
        assert!(
            status["note"]
                .as_str()
                .is_some_and(|n| n.contains("worktree folder is gone")),
            "{status}"
        );
    });
}

/// The four threads that stayed "working" for a week: each paused at a usage limit, was sent a
/// message by the thread that started it (kept for the reset), and lost its worktree folder
/// before the limit reset. At the reset the message can't go (no folder to run in) and is held
/// with the thread; that isn't work, and it leaves its starter room to start threads.
#[test]
fn a_message_held_for_a_missing_worktree_doesnt_keep_its_thread_at_work() {
    run(async |cx| {
        let trek = open(cx);
        let exec = cx.executor();
        let (start, base) = (exec.now(), trek_core::store::now_ms());
        trek.update(cx, move |ws, _| {
            ws.clock = trek_app::workspace::Clock::new(move || {
                base + (exec.now() - start).as_millis() as i64
            })
        });
        let (id, new) = worktree_thread(&trek, cx, "mock:limit 5s").await;
        let thread = new.clone();
        trek.wait(cx, "the limit to pause the thread", |ws| {
            ws.pause(&thread).is_some() && !ws.turn_running(&thread)
        })
        .await;
        assert_eq!(state(&trek, cx, &new), ThreadState::Paused);
        let sent = trek
            .update(cx, |ws, cx| {
                ws.send_to_thread(&id, &new, Some("Stop here: it's merged."), None, cx)
            })
            .expect("kept for the reset");
        assert_eq!(sent["status"], "paused", "{sent}");
        let pause = trek.read(cx, |ws, _| ws.pause(&new).cloned()).unwrap();
        assert!(pause.resume && pause.queued.len() == 1, "{pause:?}");
        remove_worktree(&trek, cx, &new);
        // The reset, and the minute after it.
        let session = trek
            .read(cx, |ws, _| {
                ws.thread(&new).and_then(|t| t.native_id.clone())
            })
            .expect("a session");
        trek_agents::mock::lift_limit(&session);
        let now = trek.read(cx, |ws, _| ws.now());
        let wait = (pause.resets_at.unwrap() - now + trek_core::limit::RESUME_GRACE_MS) / 1000;
        for _ in 0..(wait as u64 + 60).div_ceil(5) {
            cx.executor()
                .advance_clock(std::time::Duration::from_secs(5));
            cx.run_until_parked();
        }
        let thread = new.clone();
        trek.wait(cx, "the pause to end", |ws| ws.pause(&thread).is_none())
            .await;
        cx.run_until_parked();
        // The message is still the thread's, unsent.
        assert_eq!(trek.read(cx, |ws, _| ws.queued(&new)), 1);
        assert!(!trek.read(cx, |ws, _| ws.turn_running(&new)));
        assert_eq!(state(&trek, cx, &new), ThreadState::Finished);
        assert_eq!(at_work(&trek, cx, &id), 0);
        trek.update(cx, |ws, cx| {
            ws.start_agent_thread(&id, &json!({ "prompt": "hi" }), cx)
        })
        .expect("room for a thread");
    });
}

/// Wake-up blocks about threads it started in `id`'s transcript.
fn wakes_in(ws: &trek_app::workspace::Workspace, id: &str) -> usize {
    ws.live.get(id).map_or(0, |l| {
        l.items
            .iter()
            .filter_map(|i| {
                if let Item::User { text, .. } = i {
                    Some(text)
                } else {
                    None
                }
            })
            .filter(|t| trek_core::orchestrate::is_thread_wake(t))
            .map(|t| t.matches("[Trek] Thread “").count())
            .sum()
    })
}

#[test]
fn a_thread_the_agent_started_wakes_it_when_it_finishes() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.send(cx, "mock:start-thread mock:long 1s");
        trek.wait_done(cx, &id, RunState::Idle).await;
        let new = started(&trek, cx, &id).pop().expect("a thread");
        // It finishes; its starter takes a turn for the news, as it does for a sub-agent's.
        let caller = id.clone();
        trek.wait(cx, "the wake-up", move |ws| wakes_in(ws, &caller) == 1)
            .await;
        trek.wait_done(cx, &id, RunState::Idle).await;
        let wake = trek.items(cx, &id).into_iter().find_map(|i| match i {
            Item::User { text, .. } if trek_core::orchestrate::is_thread_wake(&text) => Some(text),
            _ => None,
        });
        let wake = wake.unwrap();
        assert!(
            wake.contains("“Speed up the slow tests”")
                && wake.contains(&new)
                && wake.contains(") finished:")
                && wake.contains("The full suite passed")
                && wake.contains("read_thread"),
            "{wake}"
        );
        assert!(
            trek.answers(cx, &id)
                .contains("The thread reported back: The full suite passed"),
            "{}",
            trek.answers(cx, &id)
        );
        assert!(
            trek.rows(cx).contains(&"wake".to_string()),
            "{:?}",
            trek.rows(cx)
        );
        // Once: its own turn ending wakes nothing more.
        cx.background_executor
            .timer(std::time::Duration::from_millis(1500))
            .await;
        cx.run_until_parked();
        assert_eq!(trek.read(cx, |ws, _| wakes_in(ws, &id)), 1);
        assert!(
            trek.read(cx, |ws, _| ws.store.held_reports().unwrap().is_empty()),
            "nothing left held"
        );
    });
}

#[test]
fn threads_wake_their_starter_as_asked_and_again_after_each_message() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.quiet_thread(cx);
        // notify false: nobody is woken.
        let quiet = trek
            .update(cx, |ws, cx| {
                ws.start_agent_thread(&id, &json!({ "prompt": "hi", "notify": false }), cx)
            })
            .unwrap();
        trek.wait_done(cx, &quiet, RunState::Idle).await;
        cx.background_executor
            .timer(std::time::Duration::from_millis(1500))
            .await;
        cx.run_until_parked();
        assert_eq!(trek.read(cx, |ws, _| wakes_in(ws, &id)), 0);
        // A thread that needs the user's approval says so.
        let asking = trek
            .update(cx, |ws, cx| {
                ws.start_agent_thread(&id, &json!({ "prompt": "permission" }), cx)
            })
            .unwrap();
        trek.wait_needs_you(cx, &asking).await;
        let caller = id.clone();
        trek.wait(cx, "the wake-up", move |ws| wakes_in(ws, &caller) == 1)
            .await;
        let last_wake = |trek: &Trek, cx: &TestAppContext| {
            trek.items(cx, &id)
                .into_iter()
                .rev()
                .find_map(|i| match i {
                    Item::User { text, .. } if trek_core::orchestrate::is_thread_wake(&text) => {
                        Some(text)
                    }
                    _ => None,
                })
                .unwrap()
        };
        assert!(
            last_wake(&trek, cx).contains("is waiting for the user's approval: "),
            "{}",
            last_wake(&trek, cx)
        );
        trek.update(cx, |ws, cx| ws.interrupt(&asking, cx));
        trek.wait_done(cx, &asking, RunState::Idle).await;
        trek.wait_done(cx, &id, RunState::Idle).await;
        // Stopped by the user: no news. A message from its starter wakes it again when it's done.
        assert_eq!(trek.read(cx, |ws, _| wakes_in(ws, &id)), 1);
        trek.update(cx, |ws, cx| {
            ws.send_to_thread(&id, &asking, Some("explain the startup instead"), None, cx)
        })
        .unwrap();
        let caller = id.clone();
        trek.wait(cx, "the second wake-up", move |ws| {
            wakes_in(ws, &caller) == 2
        })
        .await;
        assert!(
            last_wake(&trek, cx).contains(") finished:"),
            "{}",
            last_wake(&trek, cx)
        );
        trek.wait_done(cx, &id, RunState::Idle).await;
        // Past the cap since the user's last message, threads wake it no more.
        trek.update(cx, |ws, _| {
            let live = ws.live.get_mut(&id).unwrap();
            for _ in 0..lineage::MAX_PER_REQUEST {
                live.items.push(Item::User {
                    text: "[Trek] Thread “x” (Sol, thread t) finished:\n\nok".into(),
                    images: vec![],
                    at: None,
                    resume: None,
                    aside: false,
                });
            }
        });
        let before = trek.read(cx, |ws, _| wakes_in(ws, &id));
        let more = trek
            .update(cx, |ws, cx| {
                ws.start_agent_thread(&id, &json!({ "prompt": "hi" }), cx)
            })
            .unwrap();
        trek.wait_done(cx, &more, RunState::Idle).await;
        cx.background_executor
            .timer(std::time::Duration::from_millis(1500))
            .await;
        cx.run_until_parked();
        assert_eq!(trek.read(cx, |ws, _| wakes_in(ws, &id)), before, "capped");
        // Not lost: kept, and the transcript says so, once.
        let another = trek
            .update(cx, |ws, cx| {
                ws.start_agent_thread(&id, &json!({ "prompt": "hi" }), cx)
            })
            .unwrap();
        trek.wait_done(cx, &another, RunState::Idle).await;
        settle(cx).await;
        assert_eq!(trek.read(cx, |ws, _| wakes_in(ws, &id)), before);
        assert_eq!(kept_notices(&trek, cx, &id), 1);
        assert!(
            !trek.read(cx, |ws, _| ws.waiting(&id)),
            "it isn't at work for it"
        );
        // Nor is a request the user has settled since.
        let asking = trek
            .update(cx, |ws, cx| {
                ws.start_agent_thread(&id, &json!({ "prompt": "permission" }), cx)
            })
            .unwrap();
        trek.wait_needs_you(cx, &asking).await;
        trek.update(cx, |ws, cx| ws.interrupt(&asking, cx));
        trek.wait_done(cx, &asking, RunState::Idle).await;
        // Read meanwhile, one of them isn't news any more.
        transcript_call(&trek, cx, &id, "read_thread", json!({ "id": another }))
            .await
            .unwrap();
        // After the user's next message it hears the rest, in one message.
        trek.update(cx, |ws, cx| ws.send_to(&id, "go on".into(), vec![], cx));
        let caller = id.clone();
        trek.wait(cx, "the kept news", move |ws| {
            wakes_in(ws, &caller) == before + 1
        })
        .await;
        trek.wait_done(cx, &id, RunState::Idle).await;
        settle(cx).await;
        assert_eq!(trek.read(cx, |ws, _| wakes_in(ws, &id)), before + 1);
        let last = last_wake(&trek, cx);
        assert!(last.contains(&more) && !last.contains(&another) && !last.contains(&asking));
        assert!(trek.read(cx, |ws, _| ws.store.held_reports().unwrap().is_empty()));
    });
}

/// Long enough for any wake-up on its way to go out.
async fn settle(cx: &mut TestAppContext) {
    cx.background_executor
        .timer(std::time::Duration::from_millis(1500))
        .await;
    cx.run_until_parked();
}

fn kept_notices(trek: &Trek, cx: &TestAppContext, id: &str) -> usize {
    trek.items(cx, id)
        .iter()
        .filter(|i| matches!(i, Item::Notice { text } if text.contains("kept for this thread")))
        .count()
}

/// The threads' wake-ups `id` had, in order.
fn wakes(trek: &Trek, cx: &TestAppContext, id: &str) -> Vec<String> {
    trek.items(cx, id)
        .into_iter()
        .filter_map(|i| match i {
            Item::User { text, .. } if trek_core::orchestrate::is_thread_wake(&text) => Some(text),
            _ => None,
        })
        .collect()
}

/// A usage limit pauses a started thread: its starter hears once, however often it's met again,
/// hears that the thread carries on once it has, and then its answer.
#[test]
fn a_starter_hears_of_a_pause_once_and_of_the_thread_carrying_on() {
    run(async |cx| {
        let trek = open(cx);
        let exec = cx.executor();
        let (start, base) = (exec.now(), trek_core::store::now_ms());
        trek.update(cx, move |ws, _| {
            ws.clock = trek_app::workspace::Clock::new(move || {
                base + (exec.now() - start).as_millis() as i64
            })
        });
        let id = trek.quiet_thread(cx);
        let new = trek
            .update(cx, |ws, cx| {
                ws.start_agent_thread(&id, &json!({ "prompt": "mock:limit 5s" }), cx)
            })
            .unwrap();
        let caller = id.clone();
        trek.wait(cx, "the pause's wake-up", move |ws| {
            wakes_in(ws, &caller) == 1
        })
        .await;
        trek.wait_done(cx, &id, RunState::Idle).await;
        assert!(
            wakes(&trek, cx, &id)[0].contains("is paused at its usage limit, which resets"),
            "{:?}",
            wakes(&trek, cx, &id)
        );
        // Tried again too early, it meets the limit again: not news.
        trek.update(cx, |ws, cx| ws.end_pause(&new, true, cx));
        let thread = new.clone();
        trek.wait(cx, "the limit again", move |ws| {
            ws.pause(&thread).is_some() && !ws.turn_running(&thread)
        })
        .await;
        settle(cx).await;
        assert_eq!(wakes(&trek, cx, &id).len(), 1);
        // The limit gone, it works for more than a minute, and is stopped by nobody.
        let session = trek
            .read(cx, |ws, _| {
                ws.thread(&new).and_then(|t| t.native_id.clone())
            })
            .expect("a session");
        trek_agents::mock::lift_limit(&session);
        trek.update(cx, |ws, cx| {
            ws.end_pause(&new, false, cx);
            ws.send_to(&new, "mock:long 600s".into(), vec![], cx)
        });
        for _ in 0..14 {
            cx.executor()
                .advance_clock(std::time::Duration::from_secs(5));
            cx.run_until_parked();
        }
        let caller = id.clone();
        trek.wait(cx, "the news that it carries on", move |ws| {
            wakes_in(ws, &caller) == 2
        })
        .await;
        assert!(wakes(&trek, cx, &id)[1].contains("carries on after its usage limit"));
        trek.update(cx, |ws, cx| ws.interrupt(&new, cx));
        trek.wait_done(cx, &new, RunState::Idle).await;
        trek.wait_done(cx, &id, RunState::Idle).await;
        settle(cx).await;
        assert_eq!(
            wakes(&trek, cx, &id).len(),
            2,
            "stopped by the user: no news"
        );
    });
}

/// Its limit reset and nobody resumed it: a started thread is still stopped, not finished, and
/// says that its limit is over; taken up again, it finishes as any.
#[test]
fn a_started_thread_nobody_resumes_after_its_limit_resets_stays_paused() {
    run(async |cx| {
        let trek = open(cx);
        let exec = cx.executor();
        let (start, base) = (exec.now(), trek_core::store::now_ms());
        trek.update(cx, move |ws, _| {
            ws.clock = trek_app::workspace::Clock::new(move || {
                base + (exec.now() - start).as_millis() as i64
            })
        });
        let id = trek.quiet_thread(cx);
        let new = trek
            .update(cx, |ws, cx| {
                ws.start_agent_thread(&id, &json!({ "prompt": "mock:limit 5s" }), cx)
            })
            .unwrap();
        let caller = id.clone();
        trek.wait(cx, "the pause's wake-up", move |ws| {
            wakes_in(ws, &caller) == 1
        })
        .await;
        trek.wait_done(cx, &id, RunState::Idle).await;
        let session = trek
            .read(cx, |ws, _| {
                ws.thread(&new).and_then(|t| t.native_id.clone())
            })
            .expect("a session");
        trek_agents::mock::lift_limit(&session);
        for _ in 0..30 {
            cx.executor()
                .advance_clock(std::time::Duration::from_secs(1));
            cx.run_until_parked();
        }
        let status = trek.read(cx, |ws, _| ws.thread_status(&id, &new).unwrap());
        assert_eq!(status["status"], "paused", "{status}");
        assert!(
            (status["note"].as_str()).is_some_and(|n| n.contains("limit has reset")),
            "{status}"
        );
        let list = trek.read(cx, |ws, _| ws.list_threads(&id, &json!({})).unwrap());
        assert_eq!(list["threads"][0]["status"], "paused", "{list}");
        assert!(
            trek.read(cx, |ws, _| ws
                .pause(&new)
                .is_some_and(|p| p.cleared && p.resets_at.is_none())),
            "its bar offers to resume it"
        );
        settle(cx).await;
        assert_eq!(wakes(&trek, cx, &id).len(), 1, "a reset alone isn't news");

        trek.update(cx, |ws, cx| ws.send_to(&new, "go on".into(), vec![], cx));
        let caller = id.clone();
        trek.wait(cx, "the answer's wake-up", move |ws| {
            wakes_in(ws, &caller) == 2
        })
        .await;
        let status = trek.read(cx, |ws, _| ws.thread_status(&id, &new).unwrap());
        assert_eq!(status["status"], "finished", "{status}");
        assert!(wakes(&trek, cx, &id)[1].contains(") finished:"));
        assert!(trek.read(cx, |ws, _| ws.pause(&new).is_none()));
    });
}

/// A transcript call from `thread`'s agent, as `trek-mcp orchestrate` passes it on; its answer.
async fn transcript_call(
    trek: &Trek,
    cx: &mut TestAppContext,
    thread: &str,
    method: &str,
    params: serde_json::Value,
) -> Result<serde_json::Value, String> {
    let (reply, answer) = async_channel::unbounded();
    trek.update(cx, |ws, cx| {
        ws.handle_call(
            trek_app::ipc::Call {
                thread: thread.to_string(),
                method: method.into(),
                params,
                reply,
            },
            cx,
        )
    });
    match answer.recv().await {
        Ok(trek_app::ipc::Reply::Done(result)) => result,
        other => panic!("{other:?}"),
    }
}

/// The ids `list_threads` answers `asked` with.
fn ids_of(trek: &Trek, cx: &TestAppContext, caller: &str, asked: serde_json::Value) -> Vec<String> {
    list_of(trek, cx, caller, asked)["threads"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["id"].as_str().unwrap().to_string())
        .collect()
}

fn allow(trek: &Trek, cx: &mut TestAppContext, others: OtherThreads) {
    trek.update(cx, |ws, _| ws.settings.permissions.other_threads = others);
}

fn write_to(
    trek: &Trek,
    cx: &mut TestAppContext,
    (from, to): (&str, &str),
    text: &str,
    when: Option<&str>,
) -> Result<serde_json::Value, String> {
    let sent = trek.update(cx, |ws, cx| {
        ws.send_to_thread(from, to, Some(text), when, cx)
    });
    cx.run_until_parked();
    sent
}

#[test]
fn an_agent_reaches_its_projects_threads_and_every_ones_only_if_allowed() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.quiet_thread(cx);
        let other = trek.quiet_thread(cx);
        let side = stored_thread(&trek, cx, |t| t.side_of = Some(other.clone()));
        let kid = stored_thread(&trek, cx, |t| t.parent_id = Some(other.clone()));
        let put_away = trek.quiet_thread(cx);
        trek.update(cx, |ws, cx| ws.archive(&put_away, cx));
        let elsewhere = common::new_project("elsewhere");
        let theirs = stored_thread(&trek, cx, |t| {
            let project = trek_core::store::Store::in_memory().unwrap();
            let there = project
                .create_thread(
                    Some(&elsewhere),
                    mock(),
                    None,
                    trek_core::Effort::Medium,
                    HandHolding::Auto,
                )
                .unwrap();
            (t.project_id, t.cwd) = (there.project_id, there.cwd);
            t.hand_holding = HandHolding::Supervised;
        });

        // Nothing of the kind until the user allows it.
        for asked in [
            json!({ "scope": "project" }),
            json!({ "scope": "all" }),
            json!({ "archived": true }),
        ] {
            let why = trek
                .read(cx, |ws, _| ws.list_threads(&id, &asked))
                .unwrap_err();
            assert!(why.contains("Settings › Permissions"), "{why}");
        }
        for asked in [
            trek.read(cx, |ws, _| ws.thread_status(&id, &other)),
            trek.read(cx, |ws, _| ws.read_thread(&id, &other)),
            write_to(&trek, cx, (&id, &other), "hi", None),
        ] {
            let why = asked.unwrap_err();
            assert!(why.contains("Settings › Permissions"), "{why}");
        }
        allow(&trek, cx, OtherThreads::Project);

        // Its own by default, of which it has none; the project's as asked, itself aside, with no
        // sub-agent, side chat or archived one.
        assert!(ids_of(&trek, cx, &id, json!({})).is_empty());
        let project = ids_of(&trek, cx, &id, json!({ "scope": "project" }));
        assert_eq!(project, [other.clone()], "not {side} nor {kid}");
        let archived = list_of(
            &trek,
            cx,
            &id,
            json!({ "scope": "project", "archived": true }),
        );
        assert_eq!(archived["threads"][0]["id"], put_away.as_str());
        assert_eq!(archived["threads"][0]["status"], "archived");
        assert_eq!(archived["counts"], json!({ "archived": 1 }));
        trek.read(cx, |ws, _| ws.thread_status(&id, &other))
            .expect("in reach");
        for asked in [
            trek.read(cx, |ws, _| ws.thread_status(&id, &theirs)),
            trek.read(cx, |ws, _| ws.read_thread(&id, &theirs)),
            write_to(&trek, cx, (&id, &theirs), "hi", None),
            trek.read(cx, |ws, _| ws.list_threads(&id, &json!({ "scope": "all" }))),
        ] {
            let why = asked.unwrap_err();
            assert!(why.contains("Settings › Permissions"), "{why}");
        }

        allow(&trek, cx, OtherThreads::All);
        let mut all = ids_of(&trek, cx, &id, json!({ "scope": "all" }));
        all.sort();
        let mut both = vec![other.clone(), theirs.clone()];
        both.sort();
        assert_eq!(all, both);
        assert_eq!(
            ids_of(&trek, cx, &id, json!({ "scope": "project" })),
            [other.clone()]
        );
        trek.read(cx, |ws, _| ws.read_thread(&id, &theirs))
            .expect("in reach");
        write_to(&trek, cx, (&id, &theirs), "explain the startup", None).expect("sent");

        // Nobody writes to these, nor to itself, nor from a sub-agent or a side chat.
        for (from, to, why) in [
            (&id, &side, "side chat"),
            (&id, &kid, "sub-agent"),
            (&id, &put_away, "archived"),
            (&id, &id, "this thread"),
            (&kid, &id, "sub-agent"),
            (&side, &id, "side chat"),
        ] {
            let refused = write_to(&trek, cx, (from, to), "hi", None).unwrap_err();
            assert!(refused.contains(why), "{why}: {refused}");
        }
    });
}

/// A bot works within its own access, on what comes from outside, and Muse's threads are held to
/// the same till the user lets them have more: no agent lists, follows or writes to them.
#[test]
fn bots_muses_and_editor_threads_are_out_of_reach() {
    run(async |cx| {
        use trek_core::bots::muse_control::from_muse;
        let trek = open(cx);
        allow(&trek, cx, OtherThreads::All);
        let id = trek.quiet_thread(cx);
        let muses = stored_thread(&trek, cx, |t| t.from_muse = true);
        let editor = trek.editor_chat(cx);
        let board = stored_thread(&trek, cx, |t| t.for_board = true);
        let other = trek.quiet_thread(cx);
        for scope in ["project", "all"] {
            assert_eq!(
                ids_of(&trek, cx, &id, json!({ "scope": scope })),
                [other.clone()]
            );
        }
        for asked in [
            trek.read(cx, |ws, _| ws.thread_status(&id, &muses)),
            trek.read(cx, |ws, _| ws.read_thread(&id, &muses)),
            write_to(&trek, cx, (&id, &muses), "hi", None),
        ] {
            let why = asked.unwrap_err();
            assert!(why.contains("a bot's"), "{why}");
        }
        for (from, to) in [(&id, &editor), (&editor, &id), (&id, &board), (&board, &id)] {
            let refused = write_to(&trek, cx, (from, to), "hi", None).unwrap_err();
            assert!(
                refused.contains("editor") && refused.contains("design"),
                "{refused}"
            );
        }

        // What isn't Muse's to know of stays so where it's sent.
        let kept = stored_thread(&trek, cx, |t| t.kept_from_muse = true);
        write_to(&trek, cx, (&id, &other), "explain the startup", None).unwrap();
        trek.wait_done(cx, &other, RunState::Idle).await;
        assert!(!trek.read(cx, |ws, _| ws.thread(&other).unwrap().kept_from_muse));
        write_to(&trek, cx, (&kept, &other), "explain the startup", None).unwrap();
        assert!(trek.read(cx, |ws, _| ws.thread(&other).unwrap().kept_from_muse));
        // And where it's answered or read.
        let (asks, reads) = (trek.quiet_thread(cx), trek.quiet_thread(cx));
        write_to(&trek, cx, (&asks, &kept), "explain the startup", None).unwrap();
        let waits = asks.clone();
        trek.wait(cx, "the wake-up", move |ws| wakes_in(ws, &waits) == 1)
            .await;
        transcript_call(&trek, cx, &reads, "read_thread", json!({ "id": kept }))
            .await
            .unwrap();
        for id in [&asks, &reads] {
            assert!(trek.read(cx, |ws, _| ws.thread(id).unwrap().kept_from_muse));
        }

        // Nor do Muse's words go on to another thread.
        let told = trek.quiet_thread(cx);
        trek.update(cx, |ws, cx| {
            ws.send_to(&told, from_muse("mock:say Done"), vec![], cx)
        });
        trek.wait_done(cx, &told, RunState::Idle).await;
        let refused = write_to(&trek, cx, (&told, &id), "hi", None).unwrap_err();
        assert!(refused.contains("Muse had a say"), "{refused}");
    });
}

/// What isn't Muse's to know of stays so in a thread whose agent looked it up, and in the one that
/// hears of that.
#[test]
fn what_is_kept_from_muse_stays_so_where_its_transcript_is_read_and_news_of_it_goes() {
    run(async |cx| {
        let trek = common::open_with(cx, |s| s.tools.orchestration = true);
        let kept = stored_thread(&trek, cx, |t| t.kept_from_muse = true);
        let is_kept = |trek: &Trek, cx: &TestAppContext, id: &str| {
            trek.read(cx, |ws, _| ws.thread(id).unwrap().kept_from_muse)
        };
        for (method, asked) in [
            ("transcript_read", json!({ "thread": kept })),
            ("transcript_search", json!({ "thread": kept, "query": "x" })),
        ] {
            let reads = trek.quiet_thread(cx);
            let _ = transcript_call(&trek, cx, &reads, method, asked).await;
            assert!(is_kept(&trek, cx, &reads), "{method}");
        }
        // How it stands and its last answer: nothing to it where it's out of reach.
        for method in ["thread_status", "read_thread"] {
            for others in [OtherThreads::Off, OtherThreads::Project] {
                allow(&trek, cx, others);
                let reads = trek.quiet_thread(cx);
                let asked = json!({ "id": kept });
                let told = transcript_call(&trek, cx, &reads, method, asked).await;
                assert_eq!(told.is_ok(), others != OtherThreads::Off, "{method}");
                assert_eq!(is_kept(&trek, cx, &reads), told.is_ok(), "{method}");
            }
        }
        allow(&trek, cx, OtherThreads::Off);
        // Nothing new to it in what its own sub-agent and side chat say, nor in an ordinary one.
        let reads = trek.quiet_thread(cx);
        let plain = trek.quiet_thread(cx);
        let kid = stored_thread(&trek, cx, |t| t.parent_id = Some(reads.clone()));
        let side = stored_thread(&trek, cx, |t| t.side_of = Some(reads.clone()));
        for other in [&plain, &kid, &side] {
            let asked = json!({ "thread": other });
            let _ = transcript_call(&trek, cx, &reads, "transcript_read", asked).await;
            assert!(!is_kept(&trek, cx, &reads));
        }

        // A thread it started, kept since: the news of it.
        let starter = trek.quiet_thread(cx);
        let new = trek
            .update(cx, |ws, cx| {
                ws.start_agent_thread(&starter, &json!({ "prompt": "mock:long 2s" }), cx)
            })
            .unwrap();
        let asked = json!({ "thread": kept });
        let _ = transcript_call(&trek, cx, &new, "transcript_read", asked).await;
        assert!(is_kept(&trek, cx, &new) && !is_kept(&trek, cx, &starter));
        let waits = starter.clone();
        trek.wait(cx, "the wake-up", move |ws| wakes_in(ws, &waits) == 1)
            .await;
        assert!(is_kept(&trek, cx, &starter));
    });
}

/// What `read_thread` gives of a thread, one its agent started or another in reach, has nothing in
/// it that looks like a secret.
#[test]
fn a_thread_read_by_another_keeps_its_secrets() {
    run(async |cx| {
        let trek = open(cx);
        allow(&trek, cx, OtherThreads::Project);
        let id = trek.quiet_thread(cx);
        let token = format!("ghp_{}", "a1B2".repeat(9));
        let phrase = "correct horse battery staple";
        // The second is cut for its length in the middle of what it gives away.
        let most = trek_core::orchestrate::RESULT_CAP;
        let long = "word ".repeat(most / 5 - 4);
        for (said, kept, shown) in [
            (
                format!("The build used {token}."),
                token.as_str(),
                "The build used [redacted].",
            ),
            (
                format!("{long}password=\"{phrase}\" and more"),
                "correct",
                "word",
            ),
        ] {
            for starter in [None, Some(id.clone())] {
                let other = stored_thread(&trek, cx, |t| t.started_by = starter.clone());
                let item = Item::Assistant { text: said.clone() };
                trek.update(cx, |ws, _| {
                    ws.store.append_items(&other, [(&*other, &item)]).unwrap()
                });
                let asked = json!({ "id": other });
                let read = transcript_call(&trek, cx, &id, "read_thread", asked)
                    .await
                    .unwrap();
                let answer = read["answer"].as_str().unwrap();
                assert!(answer.contains(shown) && !answer.contains(kept), "{read}");
            }
        }
    });
}

/// So does one whose status it asks for, and the news of one that's done.
#[test]
fn a_threads_status_and_news_keep_its_secrets() {
    run(async |cx| {
        let trek = open(cx);
        allow(&trek, cx, OtherThreads::Project);
        let id = trek.quiet_thread(cx);
        let other = trek.quiet_thread(cx);
        let token = format!("ghp_{}", "a1B2".repeat(9));
        let status = |cx: &TestAppContext| {
            trek.read(cx, |ws, _| ws.thread_status(&id, &other))
                .unwrap()
        };
        // At work: the step is cut for its length in the middle of the token.
        write_to(&trek, cx, (&id, &other), "mock:long 600s", None).unwrap();
        wait_state(&trek, cx, &other, ThreadState::Working).await;
        trek.update(cx, |ws, _| {
            let live = ws.live.get_mut(&other).unwrap();
            live.items.push(Item::Tool {
                id: "push-1".into(),
                title: "Run command".into(),
                detail: format!("{} git push https://{token}@example.com", "a ".repeat(40)),
                output: String::new(),
                status: trek_core::store::ToolStatus::Running,
            });
            live.revision += 1;
        });
        let step = status(cx);
        let step = step["latest_step"].as_str().unwrap();
        assert!(
            step.contains("git push") && !step.contains("ghp_"),
            "{step}"
        );
        // And done: its answer, in the status and in the news.
        let other = trek.quiet_thread(cx);
        let said = format!("mock:say The build used {token}.");
        write_to(&trek, cx, (&id, &other), &said, None).unwrap();
        let waits = id.clone();
        trek.wait(cx, "the wake-up", move |ws| wakes_in(ws, &waits) == 1)
            .await;
        let news = wakes(&trek, cx, &id);
        assert!(
            news[0].contains("The build used [redacted].") && !news[0].contains(&token),
            "{news:?}"
        );
        let done = trek
            .read(cx, |ws, _| ws.thread_status(&id, &other))
            .unwrap();
        assert_eq!(done["preview"], "The build used [redacted].", "{done}");
    });
}

/// In another project, a thread takes messages only from an agent that could start one like it
/// there: one that asks first, unless the sender has Full access.
#[test]
fn an_agent_writes_in_another_project_only_as_it_may_start_a_thread_there() {
    run(async |cx| {
        let trek = open(cx);
        allow(&trek, cx, OtherThreads::All);
        let elsewhere = common::new_project("elsewhere");
        let place = trek.read(cx, |ws, _| {
            let level = HandHolding::Supervised;
            let effort = trek_core::Effort::Medium;
            let t = (ws.store).create_thread(Some(&elsewhere), mock(), None, effort, level);
            let t = t.unwrap();
            (t.project_id, t.cwd)
        });
        let there = |level: HandHolding| {
            let (project, cwd) = place.clone();
            move |t: &mut trek_core::store::Thread| {
                (t.project_id, t.cwd, t.hand_holding) = (project, cwd, level);
            }
        };
        let with =
            |level: HandHolding| move |t: &mut trek_core::store::Thread| t.hand_holding = level;
        use HandHolding::*;
        for (mine, theirs, goes) in [
            (Auto, Supervised, true),
            (Auto, Auto, false),
            (AutoAcceptEdits, AutoAcceptEdits, false),
            (Supervised, Auto, false),
            (FullAccess, Auto, true),
            (FullAccess, FullAccess, true),
        ] {
            let from = stored_thread(&trek, cx, with(mine));
            let to = stored_thread(&trek, cx, there(theirs));
            let sent = write_to(&trek, cx, (&from, &to), "explain the startup", None);
            assert_eq!(sent.is_ok(), goes, "{mine:?} to {theirs:?}: {sent:?}");
            if let Err(why) = sent {
                assert!(why.contains("more access"), "{why}");
            }
        }
    });
}

#[test]
fn an_agent_writes_only_where_nobody_has_more_access_than_it_has() {
    run(async |cx| {
        let trek = open(cx);
        allow(&trek, cx, OtherThreads::Project);
        let id = trek.quiet_thread(cx);
        let freer = stored_thread(&trek, cx, |t| t.hand_holding = HandHolding::FullAccess);
        let refused = write_to(&trek, cx, (&id, &freer), "hi", None).unwrap_err();
        assert!(refused.contains("more access"), "{refused}");
        write_to(&trek, cx, (&freer, &id), "explain the startup", None).expect("less is fine");
        trek.wait_done(cx, &id, RunState::Idle).await;

        // Planning, it writes only to one that plans too.
        let other = trek.quiet_thread(cx);
        let plan = |trek: &Trek, cx: &mut TestAppContext, id: &str| {
            trek.update(cx, |ws, _| {
                ws.live.entry(id.to_string()).or_default().plan = true
            })
        };
        plan(&trek, cx, &id);
        let refused = write_to(&trek, cx, (&id, &other), "hi", None).unwrap_err();
        assert!(refused.contains("plan mode"), "{refused}");
        plan(&trek, cx, &other);
        write_to(&trek, cx, (&id, &other), "hi", None).expect("both plan");
    });
}

#[test]
fn an_agent_hears_the_answer_of_a_thread_it_wrote_to_without_having_started_it() {
    run(async |cx| {
        let trek = open(cx);
        allow(&trek, cx, OtherThreads::Project);
        let id = trek.quiet_thread(cx);
        let third = trek.quiet_thread(cx);
        let other = trek.quiet_thread(cx);
        let sent = write_to(&trek, cx, (&id, &other), "mock:long 2s", None).unwrap();
        assert_eq!(sent["delivery"], "started_turn", "{sent}");
        assert!(sent["note"].as_str().unwrap().contains("wakes you"));
        // It's told who wrote, and that isn't the user's word.
        let first = trek.items(cx, &other).into_iter().find_map(|i| match i {
            Item::User { text, .. } => Some(text),
            _ => None,
        });
        let first = first.unwrap();
        assert!(
            trek_core::queue::is_from_peer(&first) && first.contains(&id),
            "{first}"
        );
        // Another writes meanwhile: each hears, once.
        write_to(&trek, cx, (&third, &other), "And the docs", None).unwrap();
        for from in [&id, &third] {
            let from = from.clone();
            trek.wait(cx, "the wake-up", move |ws| wakes_in(ws, &from) == 1)
                .await;
        }
        settle(cx).await;
        for from in [&id, &third] {
            assert_eq!(trek.read(cx, |ws, _| wakes_in(ws, from)), 1);
            assert!(wakes(&trek, cx, from)[0].contains(&other));
        }
        assert_eq!(
            trek.read(cx, |ws, _| wakes_in(ws, &other)),
            0,
            "their turns for the news are none to it"
        );
        let rest = trek.read(cx, |ws, _| {
            (
                ws.store.awaited_replies().unwrap(),
                ws.store.held_reports().unwrap(),
            )
        });
        assert!(rest.0.is_empty() && rest.1.is_empty(), "{rest:?}");

        // The user's own turn there wakes nobody.
        trek.update(cx, |ws, cx| {
            ws.send_to(&other, "explain the startup".into(), vec![], cx)
        });
        trek.wait_done(cx, &other, RunState::Idle).await;
        settle(cx).await;
        assert_eq!(trek.read(cx, |ws, _| wakes_in(ws, &id)), 1);
    });
}

/// The user's turn and the user's Stop are theirs: only the agent that started a thread stops a
/// turn there, or sets it going again after a Stop.
#[test]
fn an_agent_neither_stops_nor_restarts_a_thread_it_didnt_start() {
    run(async |cx| {
        let trek = open(cx);
        allow(&trek, cx, OtherThreads::Project);
        let id = trek.quiet_thread(cx);
        let other = trek.quiet_thread(cx);
        // Stopped by the user: no news, and nothing more to it.
        write_to(&trek, cx, (&id, &other), "mock:long 600s", None).unwrap();
        let why = write_to(&trek, cx, (&id, &other), "Stop that", Some("stop_first")).unwrap_err();
        assert!(why.contains("a thread you started"), "{why}");
        assert_eq!(state(&trek, cx, &other), ThreadState::Working);
        trek.update(cx, |ws, cx| ws.interrupt(&other, cx));
        trek.wait_done(cx, &other, RunState::Idle).await;
        settle(cx).await;
        assert_eq!(trek.read(cx, |ws, _| wakes_in(ws, &id)), 0);
        assert!(trek.read(cx, |ws, _| ws.store.awaited_replies().unwrap().is_empty()));
        for when in [None, Some("after_turn")] {
            let why = write_to(&trek, cx, (&id, &other), "Go on", when).unwrap_err();
            assert!(why.contains("The user stopped that thread"), "{why}");
        }
        assert!(!trek.read(cx, |ws, _| ws.turn_running(&other)));
        // Nor into a turn its agent takes on its own, as when something it sent out reports.
        let news = trek_core::orchestrate::Report {
            id: "scout".into(),
            title: "Scout".into(),
            model: "Mock Swift".into(),
            outcome: trek_core::orchestrate::Outcome::Done("All done.".into()),
            thread: None,
        };
        let why = trek.update(cx, |ws, cx| {
            let text = trek_core::orchestrate::wake_text(&[news]);
            ws.send_to(&other, text, vec![], cx);
            assert!(ws.turn_running(&other));
            ws.send_to_thread(&id, &other, Some("Go on"), None, cx)
        });
        let why = why.unwrap_err();
        assert!(why.contains("The user stopped that thread"), "{why}");
        trek.wait_done(cx, &other, RunState::Idle).await;
        trek.update(cx, |ws, cx| {
            ws.send_to(&other, "explain the startup".into(), vec![], cx)
        });
        trek.wait_done(cx, &other, RunState::Idle).await;
        write_to(&trek, cx, (&id, &other), "Go on", None).expect("the user has gone on");
    });
}

/// Stopped by its starter's agent for a message, a thread owes its answer to whoever else wrote
/// there too.
#[test]
fn a_thread_its_starter_stops_for_a_message_answers_the_others_too() {
    run(async |cx| {
        let trek = open(cx);
        allow(&trek, cx, OtherThreads::Project);
        let id = trek.quiet_thread(cx);
        let third = trek.quiet_thread(cx);
        let new = trek
            .update(cx, |ws, cx| {
                ws.start_agent_thread(&id, &json!({ "prompt": "mock:long 600s" }), cx)
            })
            .unwrap();
        wait_state(&trek, cx, &new, ThreadState::Working).await;
        write_to(&trek, cx, (&third, &new), "And the docs", None).unwrap();
        let sent = write_to(
            &trek,
            cx,
            (&id, &new),
            "explain the startup",
            Some("stop_first"),
        )
        .unwrap();
        assert_eq!(sent["delivery"], "stopped_then_sent", "{sent}");
        for from in [&id, &third] {
            let waits = from.clone();
            trek.wait(cx, "the wake-up", move |ws| wakes_in(ws, &waits) == 1)
                .await;
            assert!(wakes(&trek, cx, from)[0].contains("How the app starts"));
        }
    });
}

/// `caller`'s agent calls `read_thread` on `id` and waits for its answer (`answered`).
fn waiting_call(
    trek: &Trek,
    cx: &mut TestAppContext,
    caller: &str,
    id: &str,
) -> async_channel::Receiver<trek_app::ipc::Reply> {
    let (reply, answer) = async_channel::unbounded();
    trek.update(cx, |ws, cx| {
        ws.handle_call(
            trek_app::ipc::Call {
                thread: caller.to_string(),
                method: "read_thread".into(),
                params: json!({ "id": id, "wait": true }),
                reply,
            },
            cx,
        )
    });
    answer
}

async fn answered(answer: &async_channel::Receiver<trek_app::ipc::Reply>) -> serde_json::Value {
    loop {
        if let trek_app::ipc::Reply::Done(read) = answer.recv().await.unwrap() {
            return read.unwrap();
        }
    }
}

/// The user's message waits behind the turn an agent's message started: the agent gets that turn's
/// answer as it ends, in its call if one waits, whatever becomes of the user's.
#[test]
fn an_agent_hears_the_turn_its_message_went_to_not_the_users_next() {
    run(async |cx| {
        let trek = open(cx);
        allow(&trek, cx, OtherThreads::Project);
        for in_a_call in [false, true] {
            let id = trek.quiet_thread(cx);
            let other = trek.quiet_thread(cx);
            write_to(&trek, cx, (&id, &other), "mock:long 2s", None).unwrap();
            trek.update(cx, |ws, _| {
                (ws.live.get_mut(&other).unwrap().queued)
                    .push(trek_core::queue::Queued::new("mock:long 600s", vec![]))
            });
            if in_a_call {
                let answer = waiting_call(&trek, cx, &id, &other);
                let read = answered(&answer).await;
                assert_eq!(read["status"], "finished", "{read}");
                assert!(read["answer"].is_string(), "{read}");
            } else {
                let waits = id.clone();
                trek.wait(cx, "the wake-up", move |ws| wakes_in(ws, &waits) == 1)
                    .await;
            }
            assert_eq!(state(&trek, cx, &other), ThreadState::Working);
            assert!(trek.read(cx, |ws, _| ws.store.awaited_replies().unwrap().is_empty()));
            // The user's own turn stopped, there's nothing more to tell.
            trek.update(cx, |ws, cx| ws.interrupt(&other, cx));
            trek.wait_done(cx, &other, RunState::Idle).await;
            settle(cx).await;
            let heard = trek.read(cx, |ws, _| wakes_in(ws, &id));
            assert_eq!(heard, usize::from(!in_a_call));
        }
    });
}

/// The user may put a thread out of an agent's reach while its call waits there: it isn't answered
/// with what the thread said then, nor woken with it if it had written there.
#[test]
fn a_call_that_waits_is_answered_only_while_the_thread_is_in_reach() {
    run(async |cx| {
        let trek = open(cx);
        for (off, wrote) in [(false, false), (true, false), (true, true)] {
            allow(&trek, cx, OtherThreads::Project);
            let id = trek.quiet_thread(cx);
            let other = trek.quiet_thread(cx);
            if wrote {
                write_to(&trek, cx, (&id, &other), "mock:long 2s", None).unwrap();
            } else {
                trek.update(cx, |ws, cx| {
                    ws.send_to(&other, "mock:long 2s".into(), vec![], cx)
                });
            }
            wait_state(&trek, cx, &other, ThreadState::Working).await;
            let answer = waiting_call(&trek, cx, &id, &other);
            if off {
                allow(&trek, cx, OtherThreads::Off);
            }
            let read = loop {
                if let trek_app::ipc::Reply::Done(read) = answer.recv().await.unwrap() {
                    break read;
                }
            };
            match off {
                false => assert_eq!(read.unwrap()["status"], "finished"),
                true => assert!(read.is_err(), "{read:?}"),
            }
            settle(cx).await;
            let (woken, awaited) = trek.read(cx, |ws, _| {
                (wakes_in(ws, &id), ws.store.awaited_replies().unwrap())
            });
            assert!(woken == 0 && awaited.is_empty(), "{woken} {awaited:?}");
        }
    });
}

/// The thread's starter, another agent that wrote there and one whose call waits on it: a call's
/// answer is news to its own caller only.
#[test]
fn a_call_that_waits_tells_only_the_agent_that_made_it() {
    run(async |cx| {
        let trek = open(cx);
        allow(&trek, cx, OtherThreads::Project);
        let id = trek.quiet_thread(cx);
        let third = trek.quiet_thread(cx);
        let new = trek
            .update(cx, |ws, cx| {
                ws.start_agent_thread(&id, &json!({ "prompt": "mock:long 2s" }), cx)
            })
            .unwrap();
        wait_state(&trek, cx, &new, ThreadState::Working).await;
        write_to(&trek, cx, (&third, &new), "And the docs", None).unwrap();
        let answer = waiting_call(&trek, cx, &third, &new);
        let read = answered(&answer).await;
        assert_eq!(read["status"], "finished", "{read}");
        let starter = id.clone();
        trek.wait(cx, "the starter's wake-up", move |ws| {
            wakes_in(ws, &starter) == 1
        })
        .await;
        settle(cx).await;
        assert_eq!(trek.read(cx, |ws, _| wakes_in(ws, &third)), 0);
        assert!(trek.read(cx, |ws, _| ws.store.awaited_replies().unwrap().is_empty()));
    });
}

#[test]
fn an_agent_writes_to_other_threads_only_so_often_before_the_user_does() {
    run(async |cx| {
        let trek = open(cx);
        allow(&trek, cx, OtherThreads::Project);
        let id = trek.quiet_thread(cx);
        let other = trek.quiet_thread(cx);
        write_to(&trek, cx, (&id, &other), "mock:long 600s", None).unwrap();
        for _ in 1..lineage::MAX_PER_REQUEST {
            write_to(&trek, cx, (&id, &other), "more", Some("after_turn")).unwrap();
        }
        let refused = write_to(&trek, cx, (&id, &other), "more", None).unwrap_err();
        assert!(
            refused.contains("since the user's last message"),
            "{refused}"
        );
        // Another agent's message isn't the user's.
        write_to(&trek, cx, (&other, &id), "explain the startup", None).unwrap();
        trek.wait_done(cx, &id, RunState::Idle).await;
        write_to(&trek, cx, (&id, &other), "more", None).unwrap_err();
        trek.update(cx, |ws, cx| {
            ws.send_to(&id, "explain the startup".into(), vec![], cx)
        });
        trek.wait_done(cx, &id, RunState::Idle).await;
        write_to(&trek, cx, (&id, &other), "more", None).expect("the user has written since");

        // The words Trek goes on with are the user's when they write them, and not when Trek does.
        let go_on = trek.read(cx, |ws, _| ws.resume_message());
        while write_to(&trek, cx, (&id, &other), "more", Some("after_turn")).is_ok() {}
        trek.update(cx, |ws, cx| ws.send_to(&id, go_on.clone(), vec![], cx));
        trek.wait_done(cx, &id, RunState::Idle).await;
        write_to(&trek, cx, (&id, &other), "more", None).unwrap_err();
        trek.update(cx, |ws, cx| ws.send_own(&id, go_on, vec![], None, cx));
        trek.wait_done(cx, &id, RunState::Idle).await;
        write_to(&trek, cx, (&id, &other), "more", None).expect("the user has written again");

        // What they wrote while it was paused meets the limit too, and goes again: asked once.
        let paused = |tries: u32| {
            let id = id.clone();
            move |ws: &trek_app::workspace::Workspace| {
                ws.pause(&id).is_some_and(|p| p.tries >= tries) && !ws.turn_running(&id)
            }
        };
        trek.update(cx, |ws, cx| {
            ws.send_to(&id, "mock:limit 3600".into(), vec![], cx)
        });
        trek.wait(cx, "the limit", paused(0)).await;
        trek.update(cx, |ws, cx| {
            ws.send_own(&id, "mock:limit 3600".into(), vec![], None, cx)
        });
        let tries = trek.read(cx, |ws, _| ws.pause(&id).unwrap().tries);
        trek.update(cx, |ws, cx| ws.end_pause(&id, true, cx));
        trek.wait(cx, "the limit again", paused(tries + 1)).await;
        write_to(&trek, cx, (&id, &other), "more", Some("after_turn")).expect("they wrote");
        while write_to(&trek, cx, (&id, &other), "more", Some("after_turn")).is_ok() {}
        trek.update(cx, |ws, cx| ws.end_pause(&id, true, cx));
        trek.wait(cx, "the limit once more", paused(tries + 2))
            .await;
        write_to(&trek, cx, (&id, &other), "more", None).expect_err("they wrote nothing more");
    });
}

#[test]
fn every_agent_can_search_its_thread_s_transcript_word_for_word() {
    run(async |cx| {
        // With the sub-agent tools off, the transcript's are still there.
        let trek = common::open_with(cx, |s| s.tools.orchestration = false);
        let id = trek.send(
            cx,
            "Why does the build fail with E0599-frobnicate in src/parser.rs?",
        );
        trek.wait_done(cx, &id, RunState::Idle).await;
        trek.send(cx, "mock:transcript frobnicate parser.rs");
        trek.wait_done(cx, &id, RunState::Idle).await;
        let said = trek.answers(cx, &id);
        assert!(
            said.contains("The transcript says:")
                && said.contains("Why does the build fail with E0599-frobnicate in src/parser.rs?")
                && said.contains("matching line"),
            "{said}"
        );
        // The log is plain text, one entry per item, each under a numbered header.
        let log = trek_core::paths::transcripts_dir().join(format!("{id}.log"));
        let text = std::fs::read_to_string(&log).unwrap();
        assert!(text.starts_with("### #1 L1 turn 1 "), "{text}");
        assert!(
            text.contains(" assistant\n") && text.contains(" turn end (took "),
            "{text}"
        );
        // Lines by number, as the search gave them.
        let read = transcript_call(
            &trek,
            cx,
            &id,
            "transcript_read",
            json!({ "start": 1, "end": 2 }),
        )
        .await
        .unwrap();
        assert!(
            read.as_str()
                .unwrap()
                .contains("2\tWhy does the build fail with E0599-frobnicate"),
            "{read}"
        );
        // Another project's thread is out of reach; a made-up one doesn't exist.
        let other = common::new_project("elsewhere");
        let theirs = trek.read(cx, |ws, _| {
            ws.store
                .create_thread(
                    Some(&other),
                    mock(),
                    None,
                    trek_core::Effort::Medium,
                    HandHolding::Supervised,
                )
                .unwrap()
                .id
        });
        let refused = transcript_call(
            &trek,
            cx,
            &id,
            "transcript_search",
            json!({ "query": "x", "thread": theirs }),
        )
        .await
        .unwrap_err();
        assert!(refused.contains("another project"), "{refused}");
        let missing = transcript_call(
            &trek,
            cx,
            &id,
            "transcript_search",
            json!({ "query": "x", "thread": "no-such-thread" }),
        )
        .await
        .unwrap_err();
        assert!(missing.contains("no thread"), "{missing}");
        // What looks like a secret stays in the thread it's in, whatever the setting.
        let token = format!("ghp_{}", "a1B2".repeat(9));
        let near = stored_thread(&trek, cx, |_| {});
        trek.update(cx, |ws, _| {
            let said = Item::Assistant {
                text: format!("The build used {token}."),
            };
            for (at, id) in [("near", &near), ("far", &id)] {
                ws.store.append_items(id, [(at, &said)]).unwrap();
            }
        });
        for (method, asked) in [
            ("transcript_read", json!({ "thread": near })),
            (
                "transcript_search",
                json!({ "thread": near, "query": "The build used" }),
            ),
        ] {
            let read = transcript_call(&trek, cx, &id, method, asked)
                .await
                .unwrap();
            let read = read.as_str().unwrap();
            assert!(
                read.contains("The build used [redacted]."),
                "{method}: {read}"
            );
        }
        let own = transcript_call(&trek, cx, &near, "transcript_read", json!({})).await;
        assert!(own.unwrap().as_str().unwrap().contains(&token), "its own");
        // Unless the user allows it. Without a start, the end is what's read.
        trek.update(cx, |ws, _| {
            ws.settings.permissions.other_threads = OtherThreads::All;
            let said = Item::Assistant {
                text: "Done elsewhere.".into(),
            };
            ws.store.append_items(&theirs, [("i1", &said)]).unwrap();
        });
        let read = transcript_call(
            &trek,
            cx,
            &id,
            "transcript_read",
            json!({ "thread": theirs }),
        )
        .await
        .unwrap();
        assert!(read.as_str().unwrap().contains("Done elsewhere."), "{read}");
        // The notes every session gets say so.
        let notes = trek.read(cx, |ws, _| {
            ws.session_notes(
                &common::mock(),
                None,
                None,
                std::path::Path::new("/"),
                false,
            )
            .unwrap()
        });
        assert!(notes.contains(trek_core::session_log::AGENT_NOTE));
    });
}
