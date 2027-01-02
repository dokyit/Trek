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
    /// Starts are refused.
    refuses: bool,
    /// Starts are answered later: these.
    later: bool,
    held: Vec<trek_remote::host::Reply<String>>,
}

/// The whole run ends, with word of what hung, if `what` isn't over in time: a loop on the main
/// thread would keep it for good.
fn in_time<T>(what: &str, f: impl FnOnce() -> T) -> T {
    let (over, rx) = std::sync::mpsc::channel::<()>();
    let what = what.to_string();
    std::thread::spawn(move || {
        if rx.recv_timeout(Duration::from_secs(20))
            == Err(std::sync::mpsc::RecvTimeoutError::Timeout)
        {
            eprintln!("{what} never ends");
            std::process::exit(101);
        }
    });
    let out = f();
    let _ = over.send(());
    out
}

/// A lead here, and its worker `t-1` on Machine E.
async fn job_there(trek: &Trek, cx: &mut TestAppContext) -> (String, String, Arc<Mutex<Ended>>) {
    job_on(trek, cx, ("Machine E", E), Rows::default()).await
}

/// The same on another one, by its name and id, whose snapshots list `rows`.
async fn job_on(
    trek: &Trek,
    cx: &mut TestAppContext,
    (computer, host): (&'static str, &'static str),
    rows: Rows,
) -> (String, String, Arc<Mutex<Ended>>) {
    let name = trek.project.file_name().unwrap().to_string_lossy();
    let ended = Arc::new(Mutex::new(Ended::default()));
    let to = ended.clone();
    let (link, _) = scripted_having(
        computer,
        tr::feature::ALL,
        vec![project_there("p-1", &name)],
        rows,
        move |req, _| match req {
            tr::HostRequest::AgentThread { reply, .. } => {
                let mut to = to.lock().unwrap();
                match to.later {
                    _ if to.refuses => _ = reply.send(Err(tr::HostError::other("No room there"))),
                    true => to.held.push(reply),
                    false => _ = reply.send(Ok("t-1".into())),
                }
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
    pair_scripted(trek, cx, host, link).await;
    let path = trek.project.display().to_string();
    trek.update(cx, |ws, _| {
        let m = (ws.machines.list.iter_mut())
            .find(|m| m.id() == host)
            .unwrap();
        m.entry.projects.insert(path, "p-1".into());
    });
    let lead = trek.send(cx, "mock:say One part.");
    trek.wait_done(cx, &lead, RunState::Idle).await;
    let params =
        serde_json::json!({ "prompt": "Build it.", "title": "Build", "machine": computer });
    let started = agent_call(trek, cx, &lead, "start_thread", params)
        .await
        .unwrap();
    let id = started["id"].as_str().unwrap().to_string();
    assert_eq!(id, local_id(host, "t-1"));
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
        // In its starter's transcript too.
        let rows = trek.items(cx, &lead);
        let row = trek.read(cx, |ws, _| {
            (rows.iter()).find_map(|i| match i {
                Item::Tool { id, detail, .. } => {
                    trek_app::workspace::LineageRow::read(ws, id, detail)
                }
                _ => None,
            })
        });
        assert!(row.expect("the row of what it started").stopped);
        pass_by(cx);
        assert!(!(ended.lock().unwrap().stops).contains(&"t-9".to_string()));
        assert_eq!(trek.run_state(cx, &lead), RunState::Idle);
        assert!(trek.read(cx, |ws, _| wakes_in(ws, &lead)).is_empty());
    });
}

/// The row of who started one may come after its own.
#[test]
fn rows_come_from_there_in_any_order() {
    run(async |cx| {
        let trek = open(cx);
        let (lead, _, _) = job_there(&trek, cx).await;
        row_now(&trek, cx, E, working("t-1", "Build"));
        let by = |up: &str, tid: &str, title: &str| tr::ThreadSummary {
            started_by: Some(up.into()),
            ..working(tid, title)
        };
        row_now(&trek, cx, E, by("t-2", "t-3", "Tests"));
        assert_eq!(stands(&trek, cx, &lead).len(), 1, "nobody here started it");
        row_now(&trek, cx, E, by("t-1", "t-2", "Lexer"));
        let mut on: Vec<String> = (stands(&trek, cx, &lead).into_iter())
            .map(|s| s.0)
            .collect();
        on.sort();
        assert_eq!(on, ["Build", "Lexer", "Tests"]);
    });
}

/// Trek as it starts over `db`.
fn start_over(cx: &mut TestAppContext, db: &std::path::Path, project: &std::path::Path) -> Trek {
    let mut s = common::settings();
    s.user_projects.push(project.display().to_string());
    let store = trek_core::store::Store::open(db).unwrap();
    let (ws, root, window) = common::launch(cx, store, s);
    let trek = Trek {
        ws,
        root,
        window,
        project: project.to_path_buf(),
    };
    trek.render(cx);
    trek
}

/// What was stopped before its computer said how it stands, after a restart, stops once it does:
/// the turn that ran then, and none since.
#[test]
fn one_not_heard_from_yet_stops_once_it_is() {
    run(async |cx| {
        let db = new_project("stop-unseen").join("trek.sqlite");
        let project = new_project("stop-unseen-project");
        const R: (&str, &str) = ("Machine R", "machine-r");
        let trek = start_over(cx, &db, &project);
        let rows = Rows::default();
        let (lead, build, ended) = job_on(&trek, cx, R, rows.clone()).await;
        let at = now_ms();
        let row = |state, at| agent_row("t-1", "Build", state, at);
        row_now(&trek, cx, R.1, row(tr::RunState::Working, at));
        let mut trek = Some(trek);
        for (is, stops, stands_then) in [
            (row(tr::RunState::Working, at), 1, Stands::Working),
            // Given something else there after the stop.
            (row(tr::RunState::Working, at + 600_000), 0, Stands::Working),
            // Done before it.
            (row(tr::RunState::Idle, at), 0, Stands::Finished),
        ] {
            let before = trek.take().unwrap();
            before.update(cx, |ws, _| ws.machines.list.clear());
            drop(before);
            cx.run_until_parked();
            ended.lock().unwrap().stops.clear();
            let now = {
                // It says nothing for as long as this is held.
                let mut rows = rows.lock().unwrap();
                *rows = vec![is];
                let trek = start_over(cx, &db, &project);
                cx.run_until_parked();
                trek.update(cx, |ws, cx| {
                    assert!(ws.thread(&build).is_none(), "not heard from");
                    ws.stop_team(&lead, cx)
                });
                trek
            };
            now.wait(cx, "the machine's threads", |ws| {
                ws.machine_home(R.1).is_some()
            })
            .await;
            cx.background_executor
                .timer(Duration::from_millis(1500))
                .await;
            cx.run_until_parked();
            assert_eq!(ended.lock().unwrap().stops.len(), stops, "{stands_then:?}");
            assert_eq!(stands(&now, cx, &lead)[0].1, stands_then);
            trek = Some(now);
        }
        let trek = trek.unwrap();
        trek.update(cx, |ws, cx| ws.forget_machine(R.1, cx));
    });
}

/// A stop that Trek closed on, here, before it did all it's to do there is sent again at the next
/// start: for the turn it was for, and for what that one left at work, until it's done; never for
/// another turn.
#[test]
fn a_stop_is_finished_there_after_a_restart() {
    run(async |cx| {
        let db = new_project("stop-restart").join("trek.sqlite");
        let project = new_project("stop-restart-project");
        let relaunch = |cx: &mut TestAppContext| start_over(cx, &db, &project);
        const Q: (&str, &str) = ("Machine Q", "machine-q");
        // What it's asked to stop by the time Trek is back and has seen `row` there.
        let again = async |cx: &mut TestAppContext,
                           trek: Trek,
                           rows: &Rows,
                           ended: &Arc<Mutex<Ended>>,
                           row: tr::ThreadSummary| {
            trek.update(cx, |ws, _| ws.machines.list.clear());
            drop(trek);
            cx.run_until_parked();
            ended.lock().unwrap().stops.clear();
            *rows.lock().unwrap() = vec![row];
            let trek = relaunch(cx);
            trek.wait(cx, "the machine's threads", |ws| {
                ws.machine_home(Q.1).is_some()
            })
            .await;
            cx.background_executor
                .timer(Duration::from_millis(1500))
                .await;
            cx.run_until_parked();
            let stops = ended.lock().unwrap().stops.clone();
            (trek, stops)
        };
        let trek = relaunch(cx);
        let rows = Rows::default();
        let (lead, _, ended) = job_on(&trek, cx, Q, rows.clone()).await;
        let at = now_ms();
        let row = |state, at| agent_row("t-1", "Build", state, at);
        let at_it = row(tr::RunState::Working, at);
        row_now(&trek, cx, Q.1, at_it.clone());
        trek.update(cx, |ws, cx| ws.stop_team(&lead, cx));
        asked(&trek, cx, &ended, "it to be stopped", |e| {
            !e.stops.is_empty()
        })
        .await;

        // It never got there: the same turn still runs.
        let (trek, stops) = again(cx, trek, &rows, &ended, at_it).await;
        assert_eq!(stops, ["t-1"]);
        // The turn is over, and its agent's own sub-agents go on.
        let left = tr::ThreadSummary {
            busy_in_background: Some(true),
            interrupted: true,
            ..row(tr::RunState::Idle, at + 2_000)
        };
        let (trek, stops) = again(cx, trek, &rows, &ended, left.clone()).await;
        assert_eq!(stops, ["t-1"]);
        row_now(&trek, cx, Q.1, left.clone());
        pass_by(cx);
        assert_eq!(ended.lock().unwrap().stops, ["t-1"], "once while connected");
        // That one never got there either.
        let (trek, stops) = again(cx, trek, &rows, &ended, left.clone()).await;
        assert_eq!(stops, ["t-1"], "and again over the next connection");
        let over = tr::ThreadSummary {
            busy_in_background: Some(false),
            ..left.clone()
        };
        let (trek, stops) = again(cx, trek, &rows, &ended, over.clone()).await;
        assert!(stops.is_empty(), "nothing is left there: {stops:?}");
        // Long enough after it that nothing more of that turn can come.
        let later = now_ms() + 60_000;
        trek.update(cx, |ws, _| {
            ws.clock = trek_app::workspace::Clock::new(move || later)
        });
        row_now(&trek, cx, Q.1, over);
        let (trek, stops) = again(cx, trek, &rows, &ended, left).await;
        assert!(stops.is_empty(), "the stop is done with: {stops:?}");
        // And what somebody there has given it since goes on.
        trek.update(cx, |ws, cx| ws.stop_team(&lead, cx));
        asked(&trek, cx, &ended, "it to be stopped", |e| {
            !e.stops.is_empty()
        })
        .await;
        let other = row(tr::RunState::Working, at + 60_000);
        let (trek, stops) = again(cx, trek, &rows, &ended, other).await;
        assert!(stops.is_empty(), "{stops:?}");
        assert_eq!(stands(&trek, cx, &lead)[0].1, Stands::Working);
        trek.update(cx, |ws, cx| ws.forget_machine(Q.1, cx));
    });
}

/// A start the other computer refuses begins no job.
#[test]
fn a_start_refused_there_leaves_the_job_before() {
    run(async |cx| {
        let trek = open(cx);
        let (lead, _, ended) = job_there(&trek, cx).await;
        row_now(&trek, cx, E, working("t-1", "Build"));
        let over = agent_row("t-1", "Build", tr::RunState::Idle, now_ms() + 1_000);
        row_now(&trek, cx, E, over);
        std::thread::sleep(Duration::from_millis(5));
        trek.update(cx, |ws, cx| {
            ws.send_to(&lead, "mock:say Next.".into(), vec![], cx)
        });
        trek.wait_done(cx, &lead, RunState::Idle).await;
        ended.lock().unwrap().refuses = true;
        let params =
            serde_json::json!({ "prompt": "Test it.", "title": "Tests", "machine": "Machine E" });
        let no = agent_call(&trek, cx, &lead, "start_thread", params).await;
        assert!(no.unwrap_err().contains("No room there"));
        assert_eq!(
            stands(&trek, cx, &lead),
            [("Build".to_string(), Stands::Finished)]
        );
    });
}

/// A thread somebody at work there starts once its lead here is put away is on no job, and its row
/// is looked at once.
#[test]
fn a_start_there_is_on_no_job_once_its_lead_is_archived() {
    run(async |cx| {
        let trek = open(cx);
        let (lead, build, _) = job_there(&trek, cx).await;
        row_now(&trek, cx, E, working("t-1", "Build"));
        trek.update(cx, |ws, cx| ws.archive(&lead, cx));
        let under = |tid: &str| tr::ThreadSummary {
            started_by: Some("t-1".into()),
            ..working(tid, "Lexer")
        };
        in_time("taking in a new row", || {
            row_now(&trek, cx, E, under("t-2"));
            // All of them at once, as a computer comes back.
            trek.update(cx, |ws, cx| ws.reload(cx));
            row_now(&trek, cx, E, under("t-3"));
        });
        let lexer = local_id(E, "t-2");
        trek.read(cx, |ws, _| {
            assert_eq!(ws.team_lead(&build), build);
            assert_eq!(ws.team_lead(&lexer), lexer);
        });
        // Back, it leads them again, and those that start there now.
        trek.update(cx, |ws, cx| ws.unarchive(&lead, cx));
        let back = lead.clone();
        trek.wait(cx, "the lead to be back", move |ws| {
            ws.thread(&back).is_some_and(|t| t.archived_at.is_none())
        })
        .await;
        row_now(&trek, cx, E, under("t-4"));
        let lead_of = |tid: &str| trek.read(cx, |ws, _| ws.team_lead(&local_id(E, tid)));
        assert_eq!([lead_of("t-1"), lead_of("t-4")], [lead.clone(), lead]);
    });
}

/// What one is given after a stop isn't ended by what the stop had still to do.
#[test]
fn a_stop_ends_nothing_it_is_given_after_there() {
    run(async |cx| {
        let trek = open(cx);
        let (lead, build, ended) = job_there(&trek, cx).await;
        row_now(&trek, cx, E, working("t-1", "Build"));
        trek.update(cx, |ws, cx| ws.stop_team(&lead, cx));
        asked(&trek, cx, &ended, "it to be stopped", |e| {
            e.stops == ["t-1"]
        })
        .await;
        trek.update(cx, |ws, cx| {
            ws.send_to(&build, "Only the docs.".into(), vec![], cx)
        });
        // Its turn over, with sub-agents of its own at it.
        let row = tr::ThreadSummary {
            busy_in_background: Some(true),
            ..agent_row("t-1", "Build", tr::RunState::Idle, now_ms() + 1_000)
        };
        row_now(&trek, cx, E, row);
        cx.run_until_parked();
        std::thread::sleep(Duration::from_millis(50));
        cx.run_until_parked();
        assert_eq!(ended.lock().unwrap().stops, ["t-1"]);
    });
}

/// A start the other computer answers only after everyone was stopped stops too, whatever its
/// lead has been asked since.
#[test]
fn a_start_from_before_a_stop_stops_as_it_comes() {
    run(async |cx| {
        let trek = open(cx);
        let (lead, _, ended) = job_there(&trek, cx).await;
        row_now(&trek, cx, E, working("t-1", "Build"));
        ended.lock().unwrap().later = true;
        let (reply, _answer) = async_channel::unbounded();
        let params =
            serde_json::json!({ "prompt": "Test it.", "title": "Tests", "machine": "Machine E" });
        let call = trek_app::ipc::Call {
            thread: lead.clone(),
            method: "start_thread".into(),
            params,
            reply,
        };
        trek.update(cx, |ws, cx| ws.handle_call(call, cx));
        asked(&trek, cx, &ended, "the start to get there", |e| {
            e.held.len() == 1
        })
        .await;
        trek.update(cx, |ws, cx| ws.stop_team(&lead, cx));
        let row = tr::ThreadSummary {
            interrupted: true,
            ..agent_row("t-1", "Build", tr::RunState::Idle, now_ms() + 1_000)
        };
        row_now(&trek, cx, E, row);
        std::thread::sleep(Duration::from_millis(5));
        trek.update(cx, |ws, cx| {
            ws.send_to(&lead, "mock:say Something else.".into(), vec![], cx)
        });
        trek.wait_done(cx, &lead, RunState::Idle).await;
        let params = serde_json::json!({ "prompt": "mock:long 90s", "title": "Docs" });
        agent_call(&trek, cx, &lead, "start_thread", params)
            .await
            .unwrap();
        let held = ended.lock().unwrap().held.pop().unwrap();
        let _ = held.send(Ok("t-5".into()));
        asked(&trek, cx, &ended, "the late start to be stopped", |e| {
            e.stops.iter().any(|t| t == "t-5")
        })
        .await;
    });
}

/// The board isn't on other computers: a post for one there is refused, one for everyone says who
/// doesn't get it, and what one there does is shown without what reads like a key.
#[test]
fn a_post_for_one_on_another_computer_is_refused() {
    run(async |cx| {
        let trek = common::open_with(cx, |s| s.tools.team_board = true);
        let (lead, build, _) = job_there(&trek, cx).await;
        let key = format!("sk-{}-{}", "ant", "a1B2c3D4".repeat(5));
        let row = tr::ThreadSummary {
            step: Some(format!("curl -H 'x-api-key: {key}'")),
            ..working("t-1", "Build")
        };
        row_now(&trek, cx, E, row);
        let ask = |to: Option<&str>| serde_json::json!({ "kind": "needs", "text": format!("Which port? {to:?}"), "to": to });
        let no = agent_call(&trek, cx, &lead, "team_post", ask(Some(&build)))
            .await
            .unwrap_err();
        assert!(no.contains("send_to_thread"), "{no}");
        let all = agent_call(&trek, cx, &lead, "team_post", ask(None))
            .await
            .unwrap();
        let note = all["note"].as_str().unwrap();
        assert!(note.contains("on another computer"), "{note}");
        let board = agent_call(&trek, cx, &lead, "team_read", serde_json::json!({}))
            .await
            .unwrap();
        let doing = board["agents"][1]["doing"].as_str().unwrap();
        assert!(doing.contains("curl") && !doing.contains(&key), "{doing}");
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
