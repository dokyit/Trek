//! What Stop all reaches: everyone on this job, and nobody else; and that nobody on it wakes by
//! itself after (`workspace::team`).

use super::common::{self, Trek, open_with, run};
use super::{call, heard_out, pass, team_of};
use gpui_kit::TestAppContext;
use serde_json::json;
use std::path::PathBuf;
use std::time::Duration;
use trek_app::workspace::team::Stands;
use trek_core::settings::OtherThreads;
use trek_core::store::Item;
use trek_core::{RunState, orchestrate};

/// Agents that may message any thread.
fn open(cx: &mut TestAppContext) -> Trek {
    open_with(cx, |s| s.permissions.other_threads = OtherThreads::All)
}

/// What Trek told `id`'s agent of others.
fn told(trek: &Trek, cx: &TestAppContext, id: &str) -> usize {
    (trek.items(cx, id).iter())
        .filter(|i| matches!(i, Item::User { text, .. } if orchestrate::is_thread_wake(text)))
        .count()
}

/// A thread of the user's, off every job, at work until the file is there.
async fn outside(trek: &Trek, cx: &mut TestAppContext) -> (String, PathBuf) {
    let cue = trek.project.join("outside-go");
    let scene = trek.project.join("outside.scene");
    std::fs::write(&scene, format!("hold {}\nsay The answer.", cue.display())).unwrap();
    trek.update(cx, |ws, cx| ws.new_thread(cx));
    let id = trek.send(cx, &format!("mock:scene {}", scene.display()));
    at_work(trek, cx, &id).await;
    (id, cue)
}

pub async fn at_work(trek: &Trek, cx: &mut TestAppContext, id: &str) {
    let at = id.to_string();
    trek.wait(cx, "it to be at work", move |ws| {
        (ws.live.get(&at)).is_some_and(|l| l.turn_started.is_some() && l.commands.is_some())
    })
    .await;
}

async fn all_stopped(trek: &Trek, cx: &mut TestAppContext, lead: &str) {
    let at = lead.to_string();
    trek.wait(cx, "everyone to stop", move |ws| {
        (ws.team_of(&at)).is_some_and(|t| t.count(Stands::live) == 0)
    })
    .await;
}

#[test]
fn an_answer_from_off_the_job_wakes_nobody_after_a_stop() {
    run(async |cx| {
        let trek = open(cx);
        let (lead, ids) = team_of(&trek, cx, &["Parser"]).await;
        let (other, cue) = outside(&trek, cx).await;
        for id in [&lead, &ids[0]] {
            let ask = json!({ "id": other, "prompt": "mock:say Which format?" });
            call(&trek, cx, id, "send_to_thread", ask).await.unwrap();
        }
        // One it only reads once its turn is over: still there when everyone is stopped.
        let later =
            json!({ "id": other, "prompt": "mock:say And the next?", "when": "after_turn" });
        let sent = call(&trek, cx, &lead, "send_to_thread", later)
            .await
            .unwrap();
        assert_eq!(sent["delivery"], "waits_for_turn_end", "{sent}");
        let before = [told(&trek, cx, &lead), told(&trek, cx, &ids[0])];
        trek.update(cx, |ws, cx| ws.stop_team(&lead, cx));
        all_stopped(&trek, cx, &lead).await;
        assert!(trek.read(cx, |ws, _| ws.live[&other].turn_started.is_some()));
        std::fs::write(&cue, "").unwrap();
        trek.wait_done(cx, &other, RunState::Idle).await;
        pass(cx, Duration::from_secs(60));
        trek.wait_done(cx, &other, RunState::Idle).await;
        pass(cx, Duration::from_secs(60));
        assert_eq!(
            [told(&trek, cx, &lead), told(&trek, cx, &ids[0])],
            before,
            "nobody is told"
        );
        for id in [&lead, &ids[0]] {
            assert!(trek.read(cx, |ws, _| ws.live[id].turn_started.is_none()));
        }
        // The user's next message starts things as usual: it hears of what it asks after that.
        trek.update(cx, |ws, cx| {
            ws.send_to(&lead, "mock:say Go on.".into(), vec![], cx)
        });
        trek.wait_done(cx, &lead, RunState::Idle).await;
        let ask = json!({ "id": other, "prompt": "mock:say The second answer." });
        call(&trek, cx, &lead, "send_to_thread", ask).await.unwrap();
        let (at, n) = (lead.clone(), before[0]);
        trek.wait(cx, "the lead to hear", move |ws| {
            let items = &ws.live[&at].items;
            let wakes = |i: &&Item| matches!(i, Item::User { text, .. } if orchestrate::is_thread_wake(text));
            items.iter().filter(wakes).count() == n + 1
        })
        .await;
    });
}

/// Nor after Trek has been closed and opened in between, when what one of them had sent is only
/// read then.
#[test]
fn an_answer_wakes_nobody_after_a_stop_and_a_restart() {
    run(async |cx| {
        let db = common::new_project("hushed-restart").join("trek.sqlite");
        let project = common::new_project("hushed-project");
        let trek = launch(cx, &db, &project);
        let (lead, _) = team_of(&trek, cx, &["Parser"]).await;
        let (other, cue) = outside(&trek, cx).await;
        let later = json!({ "id": other, "prompt": "mock:say The next.", "when": "after_turn" });
        let sent = call(&trek, cx, &lead, "send_to_thread", later)
            .await
            .unwrap();
        assert_eq!(sent["delivery"], "waits_for_turn_end", "{sent}");
        trek.update(cx, |ws, cx| ws.stop_team(&lead, cx));
        all_stopped(&trek, cx, &lead).await;
        trek.window(cx, |window, _| window.remove_window());
        drop(trek);

        let trek = launch(cx, &db, &project);
        cx.run_until_parked();
        trek.update(cx, |ws, cx| {
            ws.ensure_loaded(&lead, cx);
            ws.ensure_loaded(&other, cx)
        });
        let before = told(&trek, cx, &lead);
        // What it was at goes along too, and ends at once.
        std::fs::write(cue, "").unwrap();
        trek.update(cx, |ws, cx| {
            ws.send_to(&other, "mock:say Where were we?".into(), vec![], cx)
        });
        trek.wait_explained(
            cx,
            "the other's answer",
            Duration::from_secs(20),
            |ws| {
                ws.live[&other].turn_started.is_none()
                    && ws.thread(&other).unwrap().run_state == RunState::Idle
            },
            |ws| format!("{:?}", ws.live[&other].items),
        )
        .await;
        let took = (trek.items(cx, &other).iter())
            .any(|i| matches!(i, Item::User { text, .. } if text.contains("The next.")));
        assert!(took, "what was sent before goes along");
        pass(cx, Duration::from_secs(60));
        assert_eq!(told(&trek, cx, &lead), before, "nobody is told");
        assert!(trek.read(cx, |ws, _| ws.live[&lead].turn_started.is_none()));
    });
}

/// The user's word to go on, when they wrote it, is a word of theirs like any other.
#[test]
fn a_typed_continue_takes_a_thread_off_the_old_job() {
    run(async |cx| {
        let trek = open(cx);
        let (lead, ids) = team_of(&trek, cx, &["Parser"]).await;
        trek.update(cx, |ws, cx| ws.stop_team(&lead, cx));
        all_stopped(&trek, cx, &lead).await;
        let go_on = trek_core::limit::CONTINUE;
        let of = |cx: &TestAppContext| trek.read(cx, |ws, _| ws.team_lead(&ids[0]));
        // Trek's own isn't.
        trek.update(cx, |ws, cx| ws.send_to(&ids[0], go_on.into(), vec![], cx));
        trek.wait_done(cx, &ids[0], RunState::Idle).await;
        assert_eq!(of(cx), lead);
        trek.update(cx, |ws, cx| {
            ws.send_own(&ids[0], go_on.into(), vec![], None, cx)
        });
        assert_eq!(of(cx), ids[0]);
    });
}

fn launch(cx: &mut TestAppContext, db: &std::path::Path, project: &std::path::Path) -> Trek {
    let mut s = common::settings();
    s.permissions.other_threads = OtherThreads::All;
    s.user_projects.push(project.display().to_string());
    let store = trek_core::store::Store::open(db).expect("store");
    store.ensure_project(project).expect("project");
    let (ws, root, window) = common::launch(cx, store, s);
    Trek {
        ws,
        root,
        window,
        project: project.to_path_buf(),
    }
}

/// What Trek answers itself asks nothing of the agent: the thread stays where it was.
#[test]
fn a_command_of_treks_leaves_a_thread_on_its_job() {
    run(async |cx| {
        let trek = open(cx);
        let (lead, ids) = team_of(&trek, cx, &["Parser"]).await;
        trek.update(cx, |ws, cx| ws.stop_team(&lead, cx));
        all_stopped(&trek, cx, &lead).await;
        for text in ["/cost", "/permissions auto", "  "] {
            trek.update(cx, |ws, cx| {
                ws.send_own(&ids[0], text.into(), vec![], None, cx)
            });
            trek.read(cx, |ws, _| {
                assert_eq!(ws.team_lead(&ids[0]), lead, "{text:?}");
                let team = ws.team_of(&lead).unwrap();
                assert_eq!(team.members[1].stands, Stands::Stopped, "{text:?}");
            });
        }
    });
}

/// A sub-agent paused at a usage limit has no turn to stop, and takes its task up again at the reset:
/// not after everyone was stopped.
#[test]
fn a_sub_agent_paused_at_a_limit_goes_on_no_more_after_a_stop() {
    run(async |cx| {
        let trek = open(cx);
        let (exec, base) = (cx.executor(), trek_core::store::now_ms());
        let start = exec.now();
        trek.update(cx, move |ws, _| {
            ws.clock = trek_app::workspace::Clock::new(move || {
                base + (exec.now() - start).as_millis() as i64
            })
        });
        let (lead, _) = team_of(&trek, cx, &["Parser"]).await;
        let task = json!({ "title": "Review", "prompt": "mock:limit 5s", "mode": "implement" });
        call(&trek, cx, &lead, "delegate_task", task).await.unwrap();
        let sub = trek.read(cx, |ws, _| ws.children(&lead)[0].id.clone());
        let at = sub.clone();
        trek.wait(cx, "the limit to pause it", move |ws| {
            ws.pause(&at).is_some() && !ws.turn_running(&at)
        })
        .await;
        heard_out(&trek, cx, &lead).await;
        trek.update(cx, |ws, cx| ws.resume_at_reset(&sub, cx));
        let stands = |cx: &TestAppContext| {
            let team = trek.read(cx, |ws, _| ws.team_of(&lead).unwrap());
            (team.members.into_iter().find(|m| m.id == sub)).map(|m| m.stands)
        };
        assert_eq!(stands(cx), Some(Stands::Paused));
        trek.update(cx, |ws, cx| ws.stop_team(&lead, cx));
        all_stopped(&trek, cx, &lead).await;
        let session = trek.read(cx, |ws, _| ws.thread(&sub).unwrap().native_id.clone());
        trek_agents::mock::lift_limit(&session.expect("a session"));
        let before = trek.items(cx, &sub).len();
        for _ in 0..60 {
            pass(cx, Duration::from_secs(5));
        }
        assert_eq!(stands(cx), Some(Stands::Stopped));
        assert_eq!(trek.items(cx, &sub).len(), before, "nothing was sent to it");
    });
}

/// One paused at a limit with a message waiting for the reset is paused after a restart too, before
/// anything says how its task went; and a stop then ends the wait.
#[test]
fn a_paused_sub_agent_isnt_done_after_a_restart() {
    run(async |cx| {
        let db = common::new_project("paused-restart").join("trek.sqlite");
        let project = common::new_project("paused-project");
        let trek = launch(cx, &db, &project);
        let (lead, ids) = team_of(&trek, cx, &["Parser"]).await;
        let task = json!({ "title": "Review", "prompt": "mock:limit 2m", "mode": "implement" });
        call(&trek, cx, &lead, "delegate_task", task).await.unwrap();
        let sub = trek.read(cx, |ws, _| ws.children(&lead)[0].id.clone());
        let at = sub.clone();
        trek.wait(cx, "the limit to pause it", move |ws| {
            ws.pause(&at).is_some() && !ws.turn_running(&at)
        })
        .await;
        heard_out(&trek, cx, &lead).await;
        trek.update(cx, |ws, cx| {
            ws.resume_at_reset(&sub, cx);
            ws.send_to(&sub, "mock:say And the tests.".into(), vec![], cx)
        });
        assert_eq!(
            trek.read(cx, |ws, _| ws.pause(&sub).unwrap().queued.len()),
            1
        );
        // Nobody is cut off, which its lead would be told of, and another thread is the one open
        // as Trek starts again.
        trek.update(cx, |ws, cx| ws.interrupt(&ids[0], cx));
        trek.wait_done(cx, &ids[0], RunState::Idle).await;
        pass(cx, Duration::from_secs(60));
        trek.wait_done(cx, &lead, RunState::Idle).await;
        trek.update(cx, |ws, cx| ws.new_thread(cx));
        let other = trek.send(cx, "mock:say Something else.");
        trek.wait_done(cx, &other, RunState::Idle).await;
        trek.window(cx, |window, _| window.remove_window());
        drop(trek);

        let trek = launch(cx, &db, &project);
        let at = lead.clone();
        trek.wait(cx, "the job", move |ws| ws.team_of(&at).is_some())
            .await;
        let stands = |cx: &TestAppContext| {
            let team = trek.read(cx, |ws, _| ws.team_of(&lead).unwrap());
            (team.members.into_iter().find(|m| m.id == sub)).map(|m| m.stands)
        };
        let read = trek.read(cx, |ws, _| ws.live.get(&lead).is_some_and(|l| l.loaded));
        assert!(!read, "the lead's transcript isn't read yet");
        assert_eq!(stands(cx), Some(Stands::Paused));
        trek.update(cx, |ws, cx| ws.stop_team(&lead, cx));
        assert_eq!(stands(cx), Some(Stands::Stopped));
        // Long past the reset.
        let session = trek.read(cx, |ws, _| ws.thread(&sub).unwrap().native_id.clone());
        trek_agents::mock::lift_limit(&session.expect("a session"));
        let later = trek_core::store::now_ms() + 600_000;
        trek.update(cx, |ws, _| {
            ws.clock = trek_app::workspace::Clock::new(move || later)
        });
        for _ in 0..60 {
            pass(cx, Duration::from_secs(5));
        }
        assert_eq!(stands(cx), Some(Stands::Stopped));
        let went = (trek.items(cx, &sub).iter())
            .any(|i| matches!(i, Item::User { text, .. } if text.contains("And the tests.")));
        assert!(!went, "what waited for the reset doesn't go");
    });
}

/// A thread of an old job that the user goes on with alone is off the next one, whichever of the
/// two is stopped.
#[test]
fn a_stop_leaves_the_threads_of_an_old_job_alone() {
    run(async |cx| {
        let trek = open(cx);
        let lead = trek.send(cx, "mock:say Two parts.");
        trek.wait_done(cx, &lead, RunState::Idle).await;
        let mut olds = vec![];
        for title in ["Old", "Older"] {
            let params = json!({ "title": title, "prompt": "mock:say Done." });
            let old = call(&trek, cx, &lead, "start_thread", params)
                .await
                .unwrap();
            let old = old["id"].as_str().unwrap().to_string();
            trek.wait_done(cx, &old, RunState::Idle).await;
            heard_out(&trek, cx, &lead).await;
            olds.push(old);
        }
        let [old, older] = olds.try_into().unwrap();
        assert_eq!(trek.read(cx, |ws, _| ws.team_lead(&old)), lead);
        let next = async |cx: &mut TestAppContext, title: &str| {
            std::thread::sleep(Duration::from_millis(5));
            trek.update(cx, |ws, cx| {
                ws.send_to(&lead, "mock:say Next.".into(), vec![], cx)
            });
            trek.wait_done(cx, &lead, RunState::Idle).await;
            let params = json!({ "title": title, "prompt": "mock:long 90s" });
            let new = call(&trek, cx, &lead, "start_thread", params).await;
            let new = new.unwrap()["id"].as_str().unwrap().to_string();
            at_work(&trek, cx, &new).await;
            new
        };
        // The user goes on in the old one alone, and the lead is given another job.
        std::thread::sleep(Duration::from_millis(5));
        trek.update(cx, |ws, cx| {
            ws.send_to(&old, "mock:long 90s".into(), vec![], cx)
        });
        at_work(&trek, cx, &old).await;
        let new = next(cx, "New").await;
        let on = |cx: &TestAppContext| {
            let team = trek.read(cx, |ws, _| ws.team_of(&lead).unwrap());
            (team.members.into_iter().map(|m| m.id)).collect::<Vec<_>>()
        };
        assert_eq!(on(cx), [lead.clone(), new.clone()]);
        let works = |cx: &TestAppContext, id: &str| {
            trek.read(cx, |ws, _| ws.live[id].turn_started.is_some())
        };
        // From an old one there's no job to stop but its own, gone on with or not.
        for old in [&old, &older] {
            assert_eq!(trek.read(cx, |ws, _| ws.team_lead(old)), *old);
        }
        trek.update(cx, |ws, cx| ws.stop_team(&lead, cx));
        all_stopped(&trek, cx, &lead).await;
        assert!(works(cx, &old), "the user's own work goes on");
        // Given work in this job, it's on it, and stops with it.
        let tell = json!({ "id": old, "prompt": "mock:long 90s" });
        call(&trek, cx, &lead, "send_to_thread", tell)
            .await
            .unwrap();
        assert_eq!(trek.read(cx, |ws, _| ws.team_lead(&old)), lead);
        assert!(on(cx).contains(&old));
        trek.update(cx, |ws, cx| ws.stop_team(&lead, cx));
        all_stopped(&trek, cx, &lead).await;
        assert!(!works(cx, &old));
    });
}

/// The user goes on with a worker that's done while the others run: it stays on the job. By the lead's
/// next one it's theirs.
#[test]
fn one_the_user_works_with_stays_until_the_next_job() {
    run(async |cx| {
        let trek = open(cx);
        let (lead, ids) = team_of(&trek, cx, &["Parser", "Writer"]).await;
        trek.update(cx, |ws, cx| ws.interrupt(&ids[0], cx));
        trek.wait_done(cx, &ids[0], RunState::Idle).await;
        trek.update(cx, |ws, cx| {
            ws.send_to(&ids[0], "mock:long 90s".into(), vec![], cx)
        });
        at_work(&trek, cx, &ids[0]).await;
        let of = |cx: &TestAppContext, id: &str| trek.read(cx, |ws, _| ws.team_lead(id));
        assert_eq!(of(cx, &ids[0]), lead);
        trek.update(cx, |ws, cx| ws.interrupt(&ids[1], cx));
        trek.wait_done(cx, &ids[1], RunState::Idle).await;
        std::thread::sleep(Duration::from_millis(5));
        trek.update(cx, |ws, cx| {
            ws.send_to(&lead, "mock:say Something else.".into(), vec![], cx)
        });
        trek.wait_done(cx, &lead, RunState::Idle).await;
        assert_eq!(of(cx, &ids[0]), ids[0]);
        trek.update(cx, |ws, cx| ws.stop_team(&lead, cx));
        pass(cx, Duration::from_secs(5));
        assert!(trek.read(cx, |ws, _| ws.live[&ids[0]].turn_started.is_some()));
    });
}

/// One the user went on with holds no job open after a restart either, unless it was given more of
/// the job since.
#[test]
fn a_restart_keeps_whose_a_thread_is() {
    run(async |cx| {
        let db = common::new_project("own-restart").join("trek.sqlite");
        let project = common::new_project("own-project");
        let trek = launch(cx, &db, &project);
        let (lead, ids) = team_of(&trek, cx, &["Mine", "Theirs", "Writer"]).await;
        for id in &ids[..2] {
            trek.update(cx, |ws, cx| ws.interrupt(id, cx));
            trek.wait_done(cx, id, RunState::Idle).await;
            trek.update(cx, |ws, cx| {
                ws.send_to(id, "mock:limit 2m".into(), vec![], cx)
            });
            let at = id.clone();
            trek.wait(cx, "the limit to pause it", move |ws| {
                ws.pause(&at).is_some() && !ws.turn_running(&at)
            })
            .await;
            trek.update(cx, |ws, cx| ws.resume_at_reset(id, cx));
        }
        let own = |trek: &Trek, cx: &TestAppContext| {
            let kept = trek.read(cx, |ws, _| ws.store.team_members().unwrap());
            let own = |id: &String| kept.iter().any(|m| m.thread == *id && m.own);
            [own(&ids[0]), own(&ids[1])]
        };
        assert_eq!(own(&trek, cx), [true, true]);
        let more = json!({ "id": ids[1], "prompt": "mock:say The tests too." });
        call(&trek, cx, &lead, "send_to_thread", more)
            .await
            .unwrap();
        assert_eq!(own(&trek, cx), [true, false]);
        trek.update(cx, |ws, cx| {
            ws.archive(&ids[1], cx);
            ws.interrupt(&ids[2], cx)
        });
        trek.wait_done(cx, &ids[2], RunState::Idle).await;
        trek.window(cx, |window, _| window.remove_window());
        drop(trek);

        let trek = launch(cx, &db, &project);
        let at = lead.clone();
        trek.wait(cx, "the job", move |ws| ws.team_of(&at).is_some())
            .await;
        assert_eq!(
            trek.read(cx, |ws, _| ws.thread_state(&ids[0])),
            trek_app::workspace::ThreadState::Paused
        );
        std::thread::sleep(Duration::from_millis(5));
        trek.update(cx, |ws, cx| {
            ws.send_to(&lead, "mock:say Something else.".into(), vec![], cx)
        });
        trek.wait_done(cx, &lead, RunState::Idle).await;
        assert_eq!(
            trek.read(cx, |ws, _| ws.team_lead(&ids[0])),
            ids[0],
            "it's the user's, and the job is over"
        );
    });
}

/// Who is on a job is the same after a restart, read off the main thread.
#[test]
fn a_restart_keeps_who_is_on_the_job() {
    run(async |cx| {
        let db = common::new_project("job-restart").join("trek.sqlite");
        let project = common::new_project("job-project");
        let trek = launch(cx, &db, &project);
        let (lead, ids) = team_of(&trek, cx, &["Parser", "Mine"]).await;
        let task = json!({ "title": "Review", "prompt": "mock:long 90s" });
        call(&trek, cx, &ids[0], "delegate_task", task)
            .await
            .unwrap();
        let sub = trek.read(cx, |ws, _| ws.children(&ids[0])[0].id.clone());
        trek.update(cx, |ws, cx| ws.stop_team(&lead, cx));
        all_stopped(&trek, cx, &lead).await;
        // One the user has gone on with is theirs after it too.
        std::thread::sleep(Duration::from_millis(5));
        trek.update(cx, |ws, cx| {
            ws.send_to(&ids[1], "mock:say Mine now.".into(), vec![], cx)
        });
        trek.wait_done(cx, &ids[1], RunState::Idle).await;
        trek.window(cx, |window, _| window.remove_window());
        drop(trek);

        let trek = launch(cx, &db, &project);
        let at = lead.clone();
        trek.wait(cx, "the job", move |ws| ws.team_of(&at).is_some())
            .await;
        let team = trek.read(cx, |ws, _| ws.team_of(&lead).unwrap());
        let on: Vec<&String> = team.members.iter().map(|m| &m.id).collect();
        assert_eq!(on, [&lead, &ids[0], &sub]);
        // And that they were stopped, before their transcripts are read.
        for m in &team.members[1..] {
            assert_eq!(m.stands, Stands::Stopped, "{}", m.title);
        }
        assert_eq!(trek.read(cx, |ws, _| ws.thread_stands(&ids[0])), "Stopped");
        assert_eq!(trek.read(cx, |ws, _| ws.team_lead(&ids[1])), ids[1]);
    });
}
