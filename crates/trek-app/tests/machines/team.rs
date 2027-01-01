//! A job with agents on another computer (`workspace::team`): who is on it there, how each
//! stands, and Stop all.

use super::*;
use trek_app::workspace::team::{Ask, Stands, Took};

const E: &str = "machine-e";

/// What the other computer was asked to end.
#[derive(Default)]
struct Ended {
    stops: Vec<String>,
    /// Pauses it's not to go on from by itself.
    called_off: Vec<String>,
}

/// A lead here, and its worker `t-1` on Machine E.
async fn job_there(trek: &Trek, cx: &mut TestAppContext) -> (String, String, Arc<Mutex<Ended>>) {
    let name = trek.project.file_name().unwrap().to_string_lossy();
    let ended = Arc::new(Mutex::new(Ended::default()));
    let to = ended.clone();
    let (link, _) = scripted_having(
        "Machine E",
        tr::feature::ALL,
        vec![project_there("p-1", &name)],
        Rows::default(),
        move |req, _| match req {
            tr::HostRequest::AgentThread { reply, .. } => {
                let _ = reply.send(Ok("t-1".into()));
            }
            tr::HostRequest::Interrupt { thread_id, reply } => {
                to.lock().unwrap().stops.push(thread_id);
                let _ = reply.send(Ok(()));
            }
            tr::HostRequest::ThreadAction { req, reply } => {
                if req.action == tr::ThreadAction::CancelResume {
                    to.lock().unwrap().called_off.push(req.thread_id);
                }
                let _ = reply.send(Ok(()));
            }
            tr::HostRequest::Transcript { reply, .. } => {
                let _ = reply.send(Ok(transcript_of(&["go"])));
            }
            tr::HostRequest::MarkSeen { reply, .. } => {
                let _ = reply.send(Ok(()));
            }
            _ => {}
        },
    );
    pair_scripted(trek, cx, E, link).await;
    let path = trek.project.display().to_string();
    trek.update(cx, |ws, _| {
        let m = (ws.machines.list.iter_mut()).find(|m| m.id() == E).unwrap();
        m.entry.projects.insert(path, "p-1".into());
    });
    let lead = trek.send(cx, "mock:say One part.");
    trek.wait_done(cx, &lead, RunState::Idle).await;
    let params =
        serde_json::json!({ "prompt": "Build it.", "title": "Build", "machine": "Machine E" });
    let started = agent_call(trek, cx, &lead, "start_thread", params)
        .await
        .unwrap();
    let id = started["id"].as_str().unwrap().to_string();
    assert_eq!(id, local_id(E, "t-1"));
    (lead, id, ended)
}

fn stands(trek: &Trek, cx: &TestAppContext, lead: &str) -> Vec<(String, Stands)> {
    let team = trek.read(cx, |ws, _| ws.team_of(lead).unwrap());
    (team.members.into_iter().skip(1))
        .map(|m| (m.title, m.stands))
        .collect()
}

async fn asked(
    trek: &Trek,
    cx: &mut TestAppContext,
    ended: &Arc<Mutex<Ended>>,
    what: &str,
    is: impl Fn(&Ended) -> bool + 'static,
) {
    let ended = ended.clone();
    trek.wait(cx, what, move |_| is(&ended.lock().unwrap()))
        .await;
}

fn working(tid: &str, title: &str) -> tr::ThreadSummary {
    agent_row(tid, title, tr::RunState::Working, now_ms())
}

use trek_core::store::now_ms;

#[test]
fn what_a_worker_there_starts_is_on_the_job_and_stops_with_it() {
    run(async |cx| {
        let trek = open(cx);
        let (lead, _, ended) = job_there(&trek, cx).await;
        row_now(&trek, cx, E, working("t-1", "Build"));
        let under = |tid: &str, title: &str| tr::ThreadSummary {
            started_by: Some("t-1".into()),
            ..working(tid, title)
        };
        row_now(&trek, cx, E, under("t-2", "Lexer"));
        // Somebody else's there isn't.
        row_now(&trek, cx, E, working("t-9", "Theirs"));
        assert_eq!(
            stands(&trek, cx, &lead),
            [
                ("Build".to_string(), Stands::Working),
                ("Lexer".to_string(), Stands::Working)
            ]
        );
        trek.update(cx, |ws, cx| ws.stop_team(&lead, cx));
        asked(&trek, cx, &ended, "both to be stopped", |e| {
            e.stops.len() == 2
        })
        .await;
        assert_eq!(ended.lock().unwrap().stops, ["t-1", "t-2"]);
        // One on its way as everyone was stopped.
        row_now(&trek, cx, E, under("t-3", "Late"));
        asked(&trek, cx, &ended, "the late one to be stopped", |e| {
            e.stops.iter().any(|t| t == "t-3")
        })
        .await;
        for (tid, title) in [("t-1", "Build"), ("t-2", "Lexer"), ("t-3", "Late")] {
            let row = tr::ThreadSummary {
                interrupted: true,
                started_by: (tid != "t-1").then(|| "t-1".into()),
                ..agent_row(tid, title, tr::RunState::Idle, now_ms() + 1_000)
            };
            row_now(&trek, cx, E, row);
        }
        assert!(
            (stands(&trek, cx, &lead).iter()).all(|(_, s)| *s == Stands::Stopped),
            "{:?}",
            stands(&trek, cx, &lead)
        );
        pass_by(cx);
        assert!(!(ended.lock().unwrap().stops).contains(&"t-9".to_string()));
        assert_eq!(trek.run_state(cx, &lead), RunState::Idle);
        assert!(trek.read(cx, |ws, _| wakes_in(ws, &lead)).is_empty());
    });
}

fn pass_by(cx: &mut TestAppContext) {
    cx.executor().advance_clock(Duration::from_secs(60));
    cx.run_until_parked();
}

#[test]
fn one_paused_there_goes_on_no_more_after_a_stop() {
    run(async |cx| {
        let trek = open(cx);
        let (lead, _, ended) = job_there(&trek, cx).await;
        let paused = |resume: bool| tr::ThreadSummary {
            pause: Some(tr::LimitPause {
                resets_at: Some(now_ms() + 3_600_000),
                resume,
                ..Default::default()
            }),
            ..agent_row("t-1", "Build", tr::RunState::Idle, now_ms() + 1_000)
        };
        row_now(&trek, cx, E, paused(true));
        assert_eq!(stands(&trek, cx, &lead)[0].1, Stands::Paused);
        trek.update(cx, |ws, cx| ws.stop_team(&lead, cx));
        asked(&trek, cx, &ended, "its pause to be called off", |e| {
            e.called_off == ["t-1"]
        })
        .await;
        row_now(&trek, cx, E, paused(false));
        assert_eq!(stands(&trek, cx, &lead)[0].1, Stands::Stopped);
        let glance = trek.read(cx, |ws, _| ws.team_glance(&lead));
        assert!(glance.is_none(), "nobody is at work: {glance:?}");
        // Once the limit lifts, an older Trek there says it's idle: stopped is what it is still.
        let idle = |state| agent_row("t-1", "Build", state, now_ms() + 2_000);
        row_now(&trek, cx, E, idle(tr::RunState::Idle));
        assert_eq!(stands(&trek, cx, &lead)[0].1, Stands::Stopped);
        // Until somebody goes on with it.
        row_now(&trek, cx, E, idle(tr::RunState::Working));
        row_now(&trek, cx, E, idle(tr::RunState::Idle));
        assert_eq!(stands(&trek, cx, &lead)[0].1, Stands::Finished);
    });
}

#[test]
fn a_sub_agent_there_is_done_once_it_is() {
    run(async |cx| {
        let trek = open(cx);
        let (lead, _, _) = job_there(&trek, cx).await;
        let build = |state| tr::ThreadSummary {
            sub_agents: vec![tr::SubAgent {
                agent: tr::AgentRef::default(),
                model: None,
                title: "Review".into(),
                state,
                since: Some(now_ms()),
                thread_id: Some("t-2".into()),
                call_id: None,
            }],
            ..working("t-1", "Build")
        };
        let review = |state| tr::ThreadSummary {
            parent_id: Some("t-1".into()),
            ..agent_row("t-2", "Review", state, now_ms() + 1_000)
        };
        let of = |cx: &TestAppContext| {
            let all = stands(&trek, cx, &lead);
            all.into_iter().find(|(t, _)| t == "Review").unwrap().1
        };
        row_now(&trek, cx, E, build(tr::SubAgentState::Running));
        row_now(&trek, cx, E, review(tr::RunState::Working));
        assert_eq!(of(cx), Stands::Working);
        // Its row can come after that of who it works for, or before.
        row_now(&trek, cx, E, review(tr::RunState::Idle));
        assert_eq!(of(cx), Stands::Working);
        let done = |cx: &TestAppContext| {
            let glance = trek.read(cx, |ws, _| ws.team_glance(&lead).unwrap());
            (glance.done, glance.all)
        };
        assert_eq!(done(cx), (0, 2));
        row_now(&trek, cx, E, build(tr::SubAgentState::Done));
        assert_eq!(of(cx), Stands::Finished);
        assert_eq!(done(cx), (1, 2));
    });
}

/// What one used there isn't known here, and no total passes for the whole.
#[test]
fn the_cost_says_its_this_computers_alone() {
    run(async |cx| {
        let trek = open(cx);
        let (lead, _, _) = job_there(&trek, cx).await;
        row_now(&trek, cx, E, working("t-1", "Build"));
        let tokens = trek_core::types::TokenUsage {
            input: 1_200,
            ..Default::default()
        };
        let took = trek.read(cx, |ws, _| {
            (ws.store)
                .record_usage(&lead, now_ms(), &common::mock(), None, &tokens, None)
                .unwrap();
            let team = ws.team_of(&lead).unwrap();
            Ask::of(ws, &team).unwrap().read(&ws.store, None)
        });
        let cost = took.cost().unwrap();
        assert!(cost.ends_with("on this computer"), "{cost}");
        // Nor is when it ended, once it has.
        let until = |trek: &Trek, cx: &TestAppContext| {
            let team = trek.read(cx, |ws, _| ws.team_of(&lead).unwrap());
            Took::until(Some(&took), &team)
        };
        assert!(until(&trek, cx).is_some());
        trek.update(cx, |ws, cx| ws.stop_team(&lead, cx));
        let row = tr::ThreadSummary {
            interrupted: true,
            ..agent_row("t-1", "Build", tr::RunState::Idle, now_ms() + 1_000)
        };
        row_now(&trek, cx, E, row);
        assert_eq!(until(&trek, cx), None);
    });
}

/// The other computer's side: its limit reset and nobody resumed it there, so a thread an agent
/// here started isn't finished, as one it started there wouldn't be.
#[test]
fn one_nobody_resumes_there_isnt_finished() {
    run(async |cx| {
        let trek = common::open_with(cx, |s| s.mobile.agent_threads = true);
        let (exec, base) = (cx.executor(), now_ms());
        let start = exec.now();
        trek.update(cx, move |ws, _| {
            ws.clock = trek_app::workspace::Clock::new(move || {
                base + (exec.now() - start).as_millis() as i64
            })
        });
        let link = serve_as_machine_b(&trek, cx);
        pair(&trek, cx, link).await;
        let caller = trek.quiet_thread(cx);
        let params = serde_json::json!({ "prompt": "mock:limit 5s", "title": "Build", "machine": "Machine B" });
        let started = agent_call(&trek, cx, &caller, "start_thread", params)
            .await
            .unwrap();
        let id = started["id"].as_str().unwrap();
        let theirs = machines::split_id(id).unwrap().1.to_string();
        let at = theirs.clone();
        trek.wait(cx, "the limit to pause it", move |ws| {
            ws.pause(&at).is_some()
        })
        .await;
        let session = trek.read(cx, |ws, _| ws.thread(&theirs).unwrap().native_id.clone());
        trek_agents::mock::lift_limit(&session.expect("a session"));
        for _ in 0..30 {
            cx.executor().advance_clock(Duration::from_secs(1));
            cx.run_until_parked();
        }
        assert!(trek.read(cx, |ws, _| ws.pause(&theirs).is_some_and(|p| p.cleared)));
    });
}
