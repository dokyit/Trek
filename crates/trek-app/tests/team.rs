//! The job several agents work on: who is on it, how it shows, and stopping them all
//! (`workspace::team`). The tools are called as `trek-mcp orchestrate` passes them on.

#[path = "team/board.rs"]
mod board;
mod common;
#[path = "team/stop.rs"]
mod stop;
#[path = "team/took.rs"]
mod took;

use common::{Trek, open, run};
use gpui_kit::{AppContext as _, TestAppContext};
use serde_json::{Value, json};
use std::time::Duration;
use trek_app::workspace::team::{Squares, Stands};
use trek_app::workspace::{PanelTool, WorkspaceEvent};
use trek_core::RunState;
use trek_core::settings::OtherThreads;
use trek_core::store::Item;

async fn call(
    trek: &Trek,
    cx: &mut TestAppContext,
    thread: &str,
    method: &str,
    params: Value,
) -> Result<Value, String> {
    let (reply, answer) = async_channel::unbounded();
    let call = trek_app::ipc::Call {
        thread: thread.to_string(),
        method: method.into(),
        params,
        reply,
    };
    trek.update(cx, |ws, cx| ws.handle_call(call, cx));
    match answer.recv().await {
        Ok(trek_app::ipc::Reply::Done(result)) => result,
        other => panic!("{other:?}"),
    }
}

/// A lead that has said its piece, and a thread of its for each of `titles`, at work.
async fn team_of(trek: &Trek, cx: &mut TestAppContext, titles: &[&str]) -> (String, Vec<String>) {
    let lead = trek.send(cx, "mock:say Three parts.");
    trek.wait_done(cx, &lead, RunState::Idle).await;
    let mut ids = vec![];
    for title in titles {
        let params = json!({ "title": title, "prompt": "mock:long 90s" });
        let started = call(trek, cx, &lead, "start_thread", params).await.unwrap();
        let id = started["id"].as_str().unwrap().to_string();
        let at = id.clone();
        trek.wait(cx, "the worker to begin", move |ws| {
            ws.live
                .get(&at)
                .is_some_and(|l| l.turn_started.is_some() && l.commands.is_some())
        })
        .await;
        ids.push(id);
    }
    (lead, ids)
}

/// `lead` has been told how one of its threads stands, and is done with that.
async fn heard_out(trek: &Trek, cx: &mut TestAppContext, lead: &str) {
    let of = lead.to_string();
    trek.wait(cx, "the lead to be told", move |ws| {
        let l = &ws.live[&of];
        let told = |i: &Item| matches!(i, Item::User { text, .. } if text.starts_with("[Trek]"));
        l.turn_started.is_none() && l.items.iter().any(told)
    })
    .await;
}

fn pass(cx: &mut TestAppContext, d: Duration) {
    cx.executor().advance_clock(d);
    cx.run_until_parked();
}

#[test]
fn the_team_tool_shows_everyone_and_stops_them() {
    run(async |cx| {
        let trek = open(cx);
        let (lead, ids) = team_of(&trek, cx, &["Parser", "Writer"]).await;
        let panel = cx.read(|cx| trek.root.read(cx).right_panel.clone());
        trek.window(cx, |window, cx| {
            panel.update(cx, |p, cx| p.open_tool(PanelTool::Team, window, cx))
        });
        trek.render(cx);
        for ix in 0..3usize {
            assert!(trek.visible(cx, ("team-row", ix)), "row {ix}");
        }
        trek.click(cx, ("team-row", 1usize));
        let at = trek.thread_id(cx);
        assert!(ids.contains(&at), "a row opens its thread");
        trek.render(cx);
        assert!(
            trek.visible(cx, ("team-row", 0usize)),
            "and the tool stays on the job"
        );
        trek.click(cx, "team-stop");
        let to = lead.clone();
        trek.wait(cx, "everyone to stop", move |ws| {
            ws.team_of(&to).unwrap().count(Stands::live) == 0
        })
        .await;
        trek.render(cx);
        assert!(!trek.visible(cx, "team-stop"), "nothing is left to stop");
        // Nor to read: with nobody at work it isn't drawn again and again.
        pass(cx, Duration::from_secs(30));
        trek_app::test_support::take_renders();
        for _ in 0..12 {
            pass(cx, Duration::from_secs(5));
        }
        let renders = trek_app::test_support::take_renders();
        let drawn = renders.get("TeamPanel").copied().unwrap_or(0);
        assert!(drawn <= 2, "drawn {drawn} times in a minute");
    });
}

#[test]
fn one_row_has_the_eye_and_who_needs_the_user_comes_first() {
    run(async |cx| {
        let trek = open(cx);
        let (lead, ids) = team_of(&trek, cx, &["Parser", "Writer"]).await;
        let tell = json!({ "id": ids[1], "prompt": "Keep the old import." });
        call(&trek, cx, &lead, "send_to_thread", tell)
            .await
            .unwrap();
        trek.render(cx);
        trek.click(cx, "team-glance");
        trek.render(cx);
        // Nobody needs the user: the words last said between two of them.
        assert!(trek.visible(cx, ("team-said", 2usize)));
        assert!(!trek.visible(cx, ("team-said", 1usize)));
        // Neither keeps a to-do list: how long it has run.
        assert!(trek.visible(cx, ("team-ran", 1usize)) && trek.visible(cx, ("team-ran", 2usize)));
        let asks = json!({ "title": "Asks", "prompt": "mock:permission" });
        let asks = call(&trek, cx, &lead, "start_thread", asks).await.unwrap();
        let asks = asks["id"].as_str().unwrap().to_string();
        trek.wait_needs_you(cx, &asks).await;
        let team = trek.read(cx, |ws, _| ws.team_of(&lead).unwrap());
        assert_eq!(
            (team.members[1].id.as_str(), team.focus()),
            (&*asks, Some(1))
        );
        trek.render(cx);
        assert!(trek.visible(cx, ("team-asks", 1usize)), "what it asks");
        assert!(
            !trek.visible(cx, ("team-said", 3usize)),
            "and no more than that"
        );
        trek.click(cx, ("team-answer", 1usize));
        assert_eq!(trek.thread_id(cx), asks, "where it's answered");
    });
}

#[test]
fn a_row_says_what_another_on_the_job_told_it_and_nobody_else() {
    run(async |cx| {
        let trek = open(cx);
        trek.update(cx, |ws, _| {
            ws.settings.permissions.other_threads = OtherThreads::All
        });
        let (lead, ids) = team_of(&trek, cx, &["Parser", "Writer"]).await;
        let said = |cx: &mut TestAppContext| {
            let team = trek.read(cx, |ws, _| ws.team_of(&lead).unwrap());
            let of = team.members.into_iter().find(|m| m.id == ids[1]).unwrap();
            of.said.map(|w| (w.from, w.text))
        };
        let tell = json!({ "id": ids[1], "prompt": "Dates are in UTC." });
        call(&trek, cx, &ids[0], "send_to_thread", tell)
            .await
            .unwrap();
        let told = Some((ids[0].clone(), "Dates are in UTC.".to_string()));
        assert_eq!(said(cx), told, "another of its threads");
        trek.update(cx, |ws, cx| ws.new_thread(cx));
        let other = trek.send(cx, "mock:say Something else.");
        trek.wait_done(cx, &other, RunState::Idle).await;
        let tell = json!({ "id": ids[1], "prompt": "From another job." });
        call(&trek, cx, &other, "send_to_thread", tell)
            .await
            .unwrap();
        assert_eq!(said(cx), told, "one off the job takes nothing's place");
    });
}

#[test]
fn the_hub_names_nobody_on_the_job_twice() {
    run(async |cx| {
        let trek = open(cx);
        let (lead, ids) = team_of(&trek, cx, &["Parser"]).await;
        trek.render(cx);
        assert!(trek.visible(cx, "hub-team"));
        assert!(
            !trek.visible(cx, ("hub-lineage", 0usize)),
            "it's in the team"
        );
        // Where it came from is said nowhere else.
        trek.update(cx, |ws, cx| ws.open_thread_here(&ids[0], cx));
        trek.render(cx);
        assert!(trek.visible(cx, "hub-team"));
        assert!(trek.visible(cx, ("hub-lineage", 0usize)));
        // A job of nobody but its sub-agents has their row, as it had.
        trek.update(cx, |ws, cx| ws.stop_team(&lead, cx));
        trek.update(cx, |ws, cx| ws.new_thread(cx));
        let alone = trek.send(cx, "mock:say One part.");
        trek.wait_done(cx, &alone, RunState::Idle).await;
        let task = json!({ "title": "Review", "prompt": "mock:long 90s" });
        call(&trek, cx, &alone, "delegate_task", task)
            .await
            .unwrap();
        trek.render(cx);
        assert!(trek.visible(cx, "hub-subagents") && !trek.visible(cx, "hub-team"));
    });
}

/// Trek's own sub-agent is in the team, and its agent's own beside it aren't.
#[test]
fn the_hub_lists_only_the_agents_own_sub_agents_beside_the_job() {
    run(async |cx| {
        let trek = open(cx);
        let (lead, _) = team_of(&trek, cx, &["Parser"]).await;
        trek.update(cx, |ws, cx| {
            ws.send_to(&lead, "mock:subagents 60s".into(), vec![], cx)
        });
        let own = |ws: &trek_app::workspace::Workspace, lead: &str| {
            let team = ws.team_of(lead).unwrap();
            team.members.iter().filter(|m| m.row.is_some()).count()
        };
        let at = lead.clone();
        trek.wait(cx, "its agent's own sub-agents", move |ws| own(ws, &at) > 1)
            .await;
        let task = json!({ "title": "Review", "prompt": "mock:long 90s" });
        call(&trek, cx, &lead, "delegate_task", task).await.unwrap();
        trek.render(cx);
        assert!(trek.visible(cx, "hub-team"));
        trek.click(cx, "hub-subagents");
        trek.render(cx);
        let n = trek.read(cx, |ws, _| own(ws, &lead));
        assert!(trek.visible(cx, ("hub-subagent", n - 1)));
        assert!(!trek.visible(cx, ("hub-subagent", n)), "named twice");
    });
}

/// From a window of a thread's own, its job and who is on it open in the main one, which comes
/// forward.
#[test]
fn a_thread_window_opens_its_own_job() {
    use gpui_kit::test::TestWindowExt as _;
    run(async |cx| {
        let trek = open(cx);
        let (lead, ids) = team_of(&trek, cx, &["Parser"]).await;
        let own = trek.open_thread_window(cx, &lead);
        trek.update(cx, |ws, cx| ws.new_thread(cx));
        let other = trek.send(cx, "mock:say Something else.");
        trek.wait_done(cx, &other, RunState::Idle).await;
        let forward = std::rc::Rc::new(std::cell::Cell::new(0));
        let n = forward.clone();
        cx.update(|cx| {
            cx.subscribe(&trek.ws, move |_, e: &WorkspaceEvent, _| {
                n.set(n.get() + usize::from(matches!(e, WorkspaceEvent::ActivateMain)))
            })
            .detach()
        });
        let click = |cx: &mut TestAppContext, id: gpui_kit::ElementId| {
            trek.render_in(cx, own);
            cx.update_window(own, |_, window, cx| window.click(id, cx))
                .unwrap();
            cx.run_until_parked();
        };
        click(cx, "hub".into());
        click(cx, "hub-team".into());
        assert_eq!(trek.thread_id(cx), lead);
        trek.render(cx);
        assert!(trek.visible(cx, ("team-row", 1usize)), "its job");
        assert_eq!(forward.get(), 1);
        click(cx, "team-glance".into());
        click(cx, ("team-row", 1usize).into());
        assert_eq!(trek.thread_id(cx), ids[0]);
        assert_eq!(forward.get(), 2, "the window it opens in comes forward");
    });
}

/// A lead whose agent starts a thread for each of `scenes` (a title, and the steps of its turn).
async fn scenes(trek: &Trek, cx: &mut TestAppContext, scenes: &[(String, &str)]) -> String {
    let dir = common::new_project("team-scenes");
    let lead = trek.send(cx, "mock:say Here are the parts.");
    trek.wait_done(cx, &lead, RunState::Idle).await;
    for (ix, (title, steps)) in scenes.iter().enumerate() {
        let file = dir.join(format!("{ix}.scene"));
        std::fs::write(&file, steps).unwrap();
        let prompt = format!("mock:scene {}", file.display());
        let params = json!({ "title": title, "prompt": prompt });
        call(trek, cx, &lead, "start_thread", params).await.unwrap();
    }
    lead
}

#[test]
fn the_bar_shows_the_job_by_its_agents_own_steps() {
    run(async |cx| {
        let trek = open(cx);
        let lead = scenes(
            &trek,
            cx,
            &[
                (
                    "Parser".into(),
                    "todo 2 | Read it | Port it | Test it | Say so\nwait 90 | pnpm test",
                ),
                (
                    "Writer".into(),
                    "todo 1 | Plan it | Write it | Say so\nwait 90 | pnpm test",
                ),
            ],
        )
        .await;
        let to = lead.clone();
        trek.wait(cx, "both to say how far they are", move |ws| {
            (ws.team_glance(&to)).is_some_and(|g| g.steps && g.all == 7)
        })
        .await;
        let glance = trek.read(cx, |ws, _| ws.team_glance(&lead).unwrap());
        assert_eq!((glance.done, glance.all), (3, 7));
        let Squares::Steps(steps) = &glance.squares else {
            panic!("{glance:?}");
        };
        let of: Vec<_> = (steps.iter().filter_map(|(_, s)| *s))
            .map(|s| (s.done, s.under_way, s.all))
            .collect();
        assert_eq!(of, [(2, 1, 4), (1, 1, 3)]);
        // The lead's own turn is over, and the bar stays for its job.
        trek.render(cx);
        assert!(trek.visible(cx, "team-glance"));
        trek.click(cx, "team-glance");
        trek.render(cx);
        for ix in 0..3usize {
            assert!(trek.visible(cx, ("team-row", ix)), "row {ix}");
        }
        // It folds back from where it opened.
        trek.click(cx, "team-fold");
        trek.render(cx);
        assert!(!trek.visible(cx, "team-view"));
        trek.click(cx, "team-glance");
        trek.render(cx);
        trek.click(cx, ("team-row", 2usize));
        trek.render(cx);
        assert_ne!(trek.thread_id(cx), lead, "a row opens its thread");
        assert!(!trek.visible(cx, "team-view"), "and the list goes");
    });
}

#[test]
fn many_agents_are_a_square_each_and_the_done_ones_fold_away() {
    run(async |cx| {
        let trek = open(cx);
        // At most eight are at work at once: three are done by then, and eight go on.
        let mut all: Vec<(String, &str)> = vec![];
        for n in 0..3 {
            all.push((format!("Quick {n}"), "say Done: nothing to change."));
        }
        let lead = scenes(&trek, cx, &all).await;
        let to = lead.clone();
        trek.wait(cx, "the quick ones to finish", move |ws| {
            ws.team_of(&to).unwrap().count(Stands::live) == 0
        })
        .await;
        for n in 0..8 {
            let params = json!({ "title": format!("Part {n}"), "prompt": "mock:long 90s" });
            call(&trek, cx, &lead, "start_thread", params)
                .await
                .unwrap();
        }
        let glance = trek.read(cx, |ws, _| ws.team_glance(&lead).unwrap());
        assert!(!glance.steps);
        assert_eq!((glance.done, glance.all), (3, 11));
        let Squares::Agents(squares) = &glance.squares else {
            panic!("{glance:?}");
        };
        assert_eq!(squares.len(), 11);
        assert_eq!(squares[..3], [Stands::Finished; 3]);
        trek.render(cx);
        trek.click(cx, "team-glance");
        trek.render(cx);
        let rows = |cx: &mut TestAppContext| {
            (1..12usize)
                .filter(|ix| trek.visible(cx, ("team-row", *ix)))
                .count()
        };
        assert_eq!(rows(cx), 8, "those at work");
        trek.click(cx, "team-folded");
        trek.render(cx);
        assert!(!trek.visible(cx, "team-folded"));
        let team = trek.read(cx, |ws, _| ws.team_of(&lead).unwrap());
        let done = (team.members.iter()).find(|m| !m.lead && m.stands == Stands::Finished);
        assert_eq!(
            done.unwrap().answer.as_deref(),
            Some("Done: nothing to change.")
        );
    });
}

#[test]
fn stopping_the_team_stops_everyone_and_wakes_nobody() {
    run(async |cx| {
        let trek = open(cx);
        let (lead, ids) = team_of(&trek, cx, &["Parser", "Writer"]).await;
        // One of a worker's own, a level further down.
        let task = json!({ "title": "Review", "prompt": "mock:long 90s" });
        call(&trek, cx, &ids[0], "delegate_task", task)
            .await
            .unwrap();
        // One whose end its lead is about to hear of, and one that would go on by itself.
        let go = trek.project.join("go");
        let scene = trek.project.join("quick.scene");
        std::fs::write(&scene, format!("hold {}\nsay done", go.display())).unwrap();
        let prompt = format!("mock:scene {}", scene.display());
        let params = json!({ "title": "Quick", "prompt": prompt });
        call(&trek, cx, &lead, "start_thread", params)
            .await
            .unwrap();
        let params = json!({ "title": "Limited", "prompt": "mock:limit 20s" });
        let limited = call(&trek, cx, &lead, "start_thread", params)
            .await
            .unwrap();
        let limited = limited["id"].as_str().unwrap().to_string();
        let at = limited.clone();
        trek.wait(cx, "the limit to pause it", move |ws| {
            ws.pause(&at).is_some()
        })
        .await;
        trek.update(cx, |ws, cx| ws.resume_at_reset(&limited, cx));
        heard_out(&trek, cx, &lead).await;
        let team =
            |trek: &Trek, cx: &TestAppContext| trek.read(cx, |ws, _| ws.team_of(&ids[1]).unwrap());
        let before = team(&trek, cx);
        assert_eq!(
            (before.lead.as_str(), before.members.len()),
            (lead.as_str(), 6)
        );
        assert_eq!(before.count(Stands::live), 5);
        // What the lead has heard so far (the limit) isn't what this is about.
        let woken = |trek: &Trek, cx: &TestAppContext| {
            let said = trek.items(cx, &lead).into_iter();
            said.filter(|i| matches!(i, Item::User { text, .. } if text.starts_with("[Trek]")))
                .count()
        };
        std::fs::write(&go, "").unwrap();
        let heard = woken(&trek, cx);
        trek.update(cx, |ws, cx| ws.stop_team(&lead, cx));
        let at = lead.clone();
        trek.wait(cx, "everyone to stop", move |ws| {
            ws.team_of(&at).unwrap().count(Stands::live) == 0
        })
        .await;
        pass(cx, Duration::from_secs(60));
        let after = team(&trek, cx);
        assert_eq!(after.count(Stands::live), 0, "{after:?}");
        assert_eq!(after.count(|s| s == Stands::Stopped), 5, "{after:?}");
        assert!(trek.read(cx, |ws, _| ws.pause(&limited).is_none()));
        // Nor does any of them say it's done with what it was asked.
        for id in &ids {
            assert_eq!(trek.read(cx, |ws, _| ws.thread_stands(id)), "Stopped");
        }
        assert_eq!(trek.run_state(cx, &lead), RunState::Idle);
        assert_eq!(woken(&trek, cx), heard, "nobody tells the lead");
    });
}

#[test]
fn an_archived_worker_leaves_those_it_started_on_the_job() {
    run(async |cx| {
        let trek = open(cx);
        let (lead, ids) = team_of(&trek, cx, &["Parser"]).await;
        let params = json!({ "title": "Lexer", "prompt": "mock:long 90s" });
        let under = call(&trek, cx, &ids[0], "start_thread", params)
            .await
            .unwrap();
        let under = under["id"].as_str().unwrap().to_string();
        trek.update(cx, |ws, cx| ws.archive(&ids[0], cx));
        assert_eq!(trek.read(cx, |ws, _| ws.team_lead(&under)), lead);
        trek.update(cx, |ws, cx| ws.stop_team(&lead, cx));
        let at = under.clone();
        trek.wait(cx, "it to stop too", move |ws| {
            ws.team_of(&at).unwrap().count(Stands::live) == 0
        })
        .await;
    });
}
