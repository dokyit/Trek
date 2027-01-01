//! A bot's schedule run by another computer (`docs/MULTI-MACHINE.md`, "A bot's schedule on another
//! computer"): its person says yes there once, one computer decides each run, a run that was
//! missed happens once and only there, and nothing is taken for gone while nobody can say.
//! Machine B is this same Trek here, so its bot for a schedule is in the same list.

use super::*;
use trek_app::workspace::Workspace;
use trek_app::workspace::bots::NewTrekBot;
use trek_app::workspace::schedules::{RunsOn, There};
use trek_core::bots::Schedule;

const B: &str = "machine-b";

/// A bot that works in the project every day, its last run long ago.
fn daily(trek: &Trek, cx: &mut TestAppContext, name: &str) -> String {
    let project = trek.project.clone();
    trek.update(cx, |ws, cx| {
        let new = NewTrekBot {
            name: name.into(),
            agent: Some(common::mock()),
            schedule: Some(Schedule::Day { hour: 0, minute: 0 }),
            routine: "mock:say Done.".into(),
            instructions: "Be brief.".into(),
            project: Some(project),
            ..Default::default()
        };
        let id = ws.bot_add_trek(new, cx).expect("a bot");
        (ws.bots.bots.iter_mut())
            .find(|b| b.id == id)
            .unwrap()
            .created = 0;
        id
    })
}

async fn paired(cx: &mut TestAppContext) -> Trek {
    let trek = open(cx);
    let link = serve_as_machine_b(&trek, cx);
    pair(&trek, cx, link).await;
    trek
}

fn send(trek: &Trek, cx: &mut TestAppContext, id: &str) {
    trek.update(cx, |ws, cx| ws.schedule_send(id, B, cx))
        .expect("it's asked");
}

/// B's bot for the schedule of bot `id`.
fn theirs(ws: &Workspace, id: &str) -> Option<String> {
    let name = &ws.bot(id)?.name;
    (ws.bots.bots.iter())
        .find(|b| b.id != id && &b.name == name)
        .map(|b| b.id.clone())
}

fn threads(trek: &Trek, cx: &TestAppContext, id: &str) -> usize {
    trek.read(cx, |ws, _| {
        let t = ws.bot(id).and_then(|b| b.trek.as_ref());
        t.map_or(0, |t| t.threads.len())
    })
}

fn tick(trek: &Trek, cx: &mut TestAppContext) {
    trek.update(cx, |ws, cx| ws.bots_tick(cx));
    cx.run_until_parked();
}

async fn until(
    trek: &Trek,
    cx: &mut TestAppContext,
    id: &str,
    what: &str,
    is: impl Fn(&RunsOn) -> bool,
) {
    trek.wait_explained(
        cx,
        what,
        REAL_TIME_LIMIT,
        |ws| is(&ws.runs_on(id)),
        |ws| format!("{:?}, {:?}", ws.runs_on(id), ws.bots.errors.get(id)),
    )
    .await;
}

fn there(on: &RunsOn) -> Option<&There> {
    match on {
        RunsOn::There(t) => Some(t),
        _ => None,
    }
}

async fn question(trek: &Trek, cx: &mut TestAppContext) {
    trek.wait(cx, "B to ask its person", |ws| {
        ws.schedule_question().is_some()
    })
    .await;
}

fn say(trek: &Trek, cx: &mut TestAppContext, yes: bool) {
    trek.update(cx, |ws, cx| {
        let q = ws.schedule_question().expect("a question");
        ws.schedule_answer(&q, yes, cx)
    });
}

/// Bot `id`'s schedule on B, its person having said yes.
async fn gone(trek: &Trek, cx: &mut TestAppContext, id: &str) -> String {
    send(trek, cx, id);
    question(trek, cx).await;
    say(trek, cx, true);
    until(trek, cx, id, "B to have it", |on| there(on).is_some()).await;
    trek.read(cx, |ws, _| theirs(ws, id)).expect("B's bot")
}

fn b_is_gone(trek: &Trek, cx: &TestAppContext) {
    trek.read(cx, |ws, _| ws.remote.as_ref().unwrap().handle.shutdown());
}

async fn offline(trek: &Trek, cx: &mut TestAppContext) {
    trek.wait(cx, "B out of reach", |ws| {
        (ws.machines.get(B)).is_some_and(|m| !m.reachable())
    })
    .await;
}

#[test]
fn a_schedule_goes_after_a_yes_runs_once_there_and_comes_back() {
    run(async |cx| {
        let trek = paired(cx).await;
        let id = daily(&trek, cx, "Quill");
        send(&trek, cx, &id);
        question(&trek, cx).await;
        let q = trek.read(cx, |ws, _| ws.schedule_question()).unwrap();
        assert_eq!(
            (q.bot.as_str(), q.when.as_str()),
            ("Quill", "every day at 00:00")
        );
        trek.read(cx, |ws, _| {
            assert!(matches!(ws.runs_on(&id), RunsOn::Asking { .. }));
            assert_eq!(theirs(ws, &id), None, "nothing is made before the yes");
        });
        say(&trek, cx, true);
        until(&trek, cx, &id, "B to have it", |on| there(on).is_some()).await;
        let b = trek.read(cx, |ws, _| theirs(ws, &id)).expect("B's bot");
        trek.read(cx, |ws, _| {
            let t = ws.bot(&b).unwrap().trek.clone().unwrap();
            assert_eq!(t.instructions, "Be brief.");
            assert_eq!(
                t.schedule, None,
                "an older Trek there would run it as its own"
            );
            let mine = ws.bot(&id).unwrap().trek.clone().unwrap();
            assert_eq!(mine.schedule, None, "nor would one here");
        });

        // Thousands of days were missed: one run, there, however often each looks.
        for _ in 0..3 {
            tick(&trek, cx);
        }
        assert_eq!(
            (threads(&trek, cx, &id), threads(&trek, cx, &b)),
            (0, 1),
            "here, there"
        );
        until(&trek, cx, &id, "its run listed here", |on| {
            there(on).is_some_and(|t| t.runs.len() == 1)
        })
        .await;
        let line = trek.read(cx, |ws, _| ws.schedule_line(ws.bot(&id).unwrap()));
        assert_eq!(line.unwrap(), "Runs every day at 00:00 on Machine B");
        let next = trek.read(cx, |ws, _| ws.schedule_times(ws.bot(&id).unwrap()).1);
        assert!(next.unwrap() > trek_core::store::now_ms());

        trek.update(cx, |ws, cx| ws.schedule_home(&id, cx));
        until(&trek, cx, &id, "it back", |on| *on == RunsOn::Here).await;
        trek.wait(cx, "B's bot gone", |ws| theirs(ws, &id).is_none())
            .await;
        tick(&trek, cx);
        assert_eq!(threads(&trek, cx, &id), 0, "it ran there today");
        trek.read(cx, |ws, _| {
            let t = ws.bot(&id).unwrap().trek.clone().unwrap();
            assert!(t.schedule.is_some() && t.last_run.is_some());
        });

        // The yes holds for the next one.
        send(&trek, cx, &id);
        until(&trek, cx, &id, "B to have it again", |on| {
            there(on).is_some()
        })
        .await;
    });
}

#[test]
fn a_no_leaves_the_schedule_here_and_says_so() {
    run(async |cx| {
        let trek = paired(cx).await;
        let id = daily(&trek, cx, "Quill");
        send(&trek, cx, &id);
        question(&trek, cx).await;
        say(&trek, cx, false);
        until(&trek, cx, &id, "it to stay here", |on| *on == RunsOn::Here).await;
        trek.read(cx, |ws, _| {
            assert!(ws.bots.errors.contains_key(&id));
            assert_eq!(theirs(ws, &id), None);
        });
        tick(&trek, cx);
        assert_eq!(threads(&trek, cx, &id), 1, "it runs here as before");
    });
}

#[test]
fn a_run_waits_for_the_other_computer_and_never_happens_here_instead() {
    run(async |cx| {
        let trek = paired(cx).await;
        let id = daily(&trek, cx, "Quill");
        let b = gone(&trek, cx, &id).await;
        // B's own runs are held while it's off, as it would be.
        trek.update(cx, |ws, _| {
            (ws.bots.bots.iter_mut())
                .find(|x| x.id == b)
                .unwrap()
                .paused = true;
        });
        b_is_gone(&trek, cx);
        offline(&trek, cx).await;
        for _ in 0..3 {
            tick(&trek, cx);
        }
        assert_eq!(threads(&trek, cx, &id), 0);
        let on = trek.read(cx, |ws, _| ws.runs_on(&id));
        let t = there(&on).expect("still B's");
        assert!(!t.reachable && t.next.unwrap() < trek_core::store::now_ms());
        let changed = trek.update(cx, |ws, cx| {
            ws.bot_set_prefs(&id, Some(common::mock()), None, None, cx)
        });
        assert!(changed.is_err(), "its setup is fixed meanwhile");

        // The person may still have it here, on their own word.
        trek.update(cx, |ws, cx| ws.schedule_home(&id, cx));
        assert!(matches!(
            trek.read(cx, |ws, _| ws.runs_on(&id)),
            RunsOn::Returning { stuck: true, .. }
        ));
        tick(&trek, cx);
        assert_eq!(threads(&trek, cx, &id), 0, "not before B has let go");
        trek.update(cx, |ws, cx| ws.schedule_home_now(&id, cx));
        assert_eq!(trek.read(cx, |ws, _| ws.runs_on(&id)), RunsOn::Here);
        tick(&trek, cx);
        tick(&trek, cx);
        assert_eq!(threads(&trek, cx, &id), 1);
    });
}

#[test]
fn pausing_here_pauses_there_and_removing_the_bot_removes_it_there() {
    run(async |cx| {
        let trek = paired(cx).await;
        let id = daily(&trek, cx, "Quill");
        let b = gone(&trek, cx, &id).await;
        let pause = |trek: &Trek, cx: &mut TestAppContext, to| {
            use trek_core::bots::Control;
            let control = if to { Control::Pause } else { Control::Resume };
            trek.update(cx, |ws, cx| ws.bot_control(&id, control, cx));
        };
        pause(&trek, cx, true);
        until(&trek, cx, &id, "B to hear of the pause", |on| {
            there(on).is_some_and(|t| t.paused && !t.telling)
        })
        .await;
        tick(&trek, cx);
        assert_eq!(threads(&trek, cx, &b), 0, "paused there");
        pause(&trek, cx, false);
        until(&trek, cx, &id, "B to hear it goes on", |on| {
            there(on).is_some_and(|t| !t.paused && !t.telling)
        })
        .await;
        tick(&trek, cx);
        assert_eq!(threads(&trek, cx, &b), 1);

        trek.update(cx, |ws, cx| ws.bot_remove(&id, cx));
        trek.wait(cx, "B's bot gone too", |ws| ws.bot(&b).is_none())
            .await;
    });
}

#[test]
fn removed_there_it_runs_nowhere_until_the_person_picks() {
    run(async |cx| {
        let trek = paired(cx).await;
        let id = daily(&trek, cx, "Quill");
        let b = gone(&trek, cx, &id).await;
        trek.update(cx, |ws, cx| ws.bot_remove(&b, cx));
        tick(&trek, cx);
        until(&trek, cx, &id, "word that B hasn't got it", |on| {
            matches!(on, RunsOn::Lost { .. })
        })
        .await;
        tick(&trek, cx);
        assert_eq!(threads(&trek, cx, &id), 0);
        trek.update(cx, |ws, cx| ws.schedule_home(&id, cx));
        assert_eq!(trek.read(cx, |ws, _| ws.runs_on(&id)), RunsOn::Here);
        tick(&trek, cx);
        assert_eq!(threads(&trek, cx, &id), 1);
    });
}

#[test]
fn unpaired_there_its_schedules_and_the_yes_go() {
    run(async |cx| {
        let trek = paired(cx).await;
        let id = daily(&trek, cx, "Quill");
        let b = gone(&trek, cx, &id).await;
        let allowed = |ws: &Workspace| {
            (ws.store.schedules().unwrap().into_iter())
                .find_map(|(key, _)| key.strip_prefix("allowed:").map(str::to_string))
        };
        let device = trek.read(cx, |ws, _| allowed(ws)).expect("the yes is kept");
        trek.update(cx, |ws, cx| ws.revoke_device(&device, cx));
        trek.read(cx, |ws, _| {
            assert!(ws.bot(&b).is_none(), "it runs there no more");
            assert_eq!(allowed(ws), None);
        });
        until(&trek, cx, &id, "it to be said here", |on| {
            matches!(on, RunsOn::Lost { may_run: true, .. })
        })
        .await;
        tick(&trek, cx);
        assert_eq!(threads(&trek, cx, &id), 0, "nor here, unasked");
        trek.update(cx, |ws, cx| ws.schedule_home_now(&id, cx));
        tick(&trek, cx);
        assert_eq!(threads(&trek, cx, &id), 1);
    });
}

#[test]
fn a_forgotten_computer_may_still_run_it_and_the_person_says_where_it_runs() {
    run(async |cx| {
        let trek = paired(cx).await;
        let id = daily(&trek, cx, "Quill");
        gone(&trek, cx, &id).await;
        assert_eq!(trek.read(cx, |ws, _| ws.schedules_on(B)), vec!["Quill"]);
        trek.update(cx, |ws, cx| ws.forget_machine(B, cx));
        assert_eq!(
            trek.read(cx, |ws, _| ws.runs_on(&id)),
            RunsOn::Lost {
                name: "Machine B".into(),
                may_run: true
            }
        );
        tick(&trek, cx);
        assert_eq!(threads(&trek, cx, &id), 0);
    });
}

#[test]
fn one_that_cant_be_saved_here_stays_on_its_way_until_it_can() {
    run(async |cx| {
        let trek = paired(cx).await;
        let id = daily(&trek, cx, "Quill");
        gone(&trek, cx, &id).await;
        let list = trek_core::bots::store::dir().join("bots.json");
        let kept = list.with_extension("kept");
        std::fs::rename(&list, &kept).unwrap();
        std::fs::create_dir_all(list.join("in the way")).unwrap();
        trek.update(cx, |ws, cx| ws.schedule_home(&id, cx));
        trek.wait(cx, "word that it can't be saved", |ws| {
            ws.bots.errors.contains_key(&id)
        })
        .await;
        for _ in 0..3 {
            tick(&trek, cx);
        }
        let on = trek.read(cx, |ws, _| ws.runs_on(&id));
        assert!(matches!(on, RunsOn::Returning { .. }), "{on:?}");
        assert_eq!(
            threads(&trek, cx, &id),
            0,
            "nothing runs on what isn't saved"
        );

        std::fs::remove_dir_all(&list).unwrap();
        std::fs::rename(&kept, &list).unwrap();
        tick(&trek, cx);
        until(&trek, cx, &id, "it back", |on| *on == RunsOn::Here).await;
        trek.wait(cx, "B's bot gone", |ws| theirs(ws, &id).is_none())
            .await;
    });
}

#[test]
fn a_bot_an_older_trek_removed_stops_on_the_other_computer() {
    run(async |cx| {
        let trek = paired(cx).await;
        let id = daily(&trek, cx, "Quill");
        let b = gone(&trek, cx, &id).await;
        trek.update(cx, |ws, _| ws.bots.bots.retain(|b| b.id != id));
        tick(&trek, cx);
        trek.wait(cx, "B's bot gone too", |ws| ws.bot(&b).is_none())
            .await;
    });
}

#[test]
fn only_a_bot_that_can_work_elsewhere_is_offered_another_computer() {
    run(async |cx| {
        let trek = paired(cx).await;
        let id = daily(&trek, cx, "Quill");
        trek.read(cx, |ws, _| {
            assert_eq!(ws.schedule_stays(ws.bot(&id).unwrap()), None);
            assert_eq!(
                ws.schedule_hosts(&id),
                vec![(B.to_string(), "Machine B".to_string(), None)]
            );
        });
        trek.update(cx, |ws, _| {
            let b = (ws.bots.bots.iter_mut()).find(|b| b.id == id).unwrap();
            b.trek.as_mut().unwrap().project = None;
        });
        trek.update(cx, |ws, cx| {
            let why = ws.schedule_stays(ws.bot(&id).unwrap());
            assert!(why.unwrap().contains("in a project"));
            assert!(ws.schedule_send(&id, B, cx).is_err());
            assert_eq!(ws.runs_on(&id), RunsOn::Here);
        });
    });
}

/// The same data in a Trek opened again, which machine B is still paired with.
fn again(trek: &Trek, cx: &mut TestAppContext) -> Trek {
    let (store, settings) = trek.read(cx, |ws, _| (ws.store.clone(), ws.settings.clone()));
    let (ws, root, window) = common::launch(cx, store, settings);
    Trek {
        ws,
        root,
        window,
        project: trek.project.clone(),
    }
}

/// Damage what's kept of where bot `id`'s schedule is.
fn damage(trek: &Trek, cx: &TestAppContext, id: &str) {
    trek.read(cx, |ws, _| {
        let of = format!("sent:{id}:");
        let rows = ws.store.schedules().unwrap();
        let (key, _) = (rows.into_iter().find(|(k, _)| k.starts_with(&of))).expect("its row");
        ws.store.set_schedule(&key, Some("{half a rec")).unwrap();
    });
}

fn has_schedule(trek: &Trek, cx: &TestAppContext, id: &str) -> bool {
    trek.read(cx, |ws, _| {
        let t = ws.bot(id).and_then(|b| b.trek.as_ref());
        t.is_some_and(|t| t.schedule.is_some())
    })
}

#[test]
fn opened_again_trek_knows_whose_run_it_is_and_runs_none_it_cant_tell() {
    run(async |cx| {
        let trek = paired(cx).await;
        let quill = daily(&trek, cx, "Quill");
        let wren = daily(&trek, cx, "Wren");
        let b = gone(&trek, cx, &quill).await;
        send(&trek, cx, &wren);
        until(&trek, cx, &wren, "B to have it", |on| there(on).is_some()).await;
        b_is_gone(&trek, cx);
        offline(&trek, cx).await;
        damage(&trek, cx, &wren);

        let opened = again(&trek, cx);
        tick(&opened, cx);
        opened.read(cx, |ws, _| {
            assert!(
                there(&ws.runs_on(&quill)).is_some(),
                "{:?}",
                ws.runs_on(&quill)
            );
            assert_eq!(ws.runs_on(&wren), RunsOn::Unknown { mine: true });
        });
        assert_eq!(
            [&quill, &wren, &b].map(|id| threads(&opened, cx, id)),
            [0, 0, 1]
        );
        // Its person says it runs here: when it ran is still known.
        assert!(!has_schedule(&opened, cx, &wren));
        opened.update(cx, |ws, cx| ws.schedule_home_now(&wren, cx));
        assert!(has_schedule(&opened, cx, &wren));
        assert_eq!(opened.read(cx, |ws, _| ws.runs_on(&wren)), RunsOn::Here);
        tick(&opened, cx);
        assert_eq!(threads(&opened, cx, &wren), 1);
    });
}

#[test]
fn a_damaged_record_is_made_again_from_what_the_other_computer_has() {
    run(async |cx| {
        let trek = open(cx);
        let mut link = serve_as_machine_b(&trek, cx);
        let road = Road::to(&mut link);
        pair(&trek, cx, link).await;
        let id = daily(&trek, cx, "Quill");
        gone(&trek, cx, &id).await;
        // B is off meanwhile, so nothing it says can come before the look at what's known here.
        road.cut();
        offline(&trek, cx).await;
        damage(&trek, cx, &id);
        let opened = again(&trek, cx);
        tick(&opened, cx);
        assert_eq!(
            opened.read(cx, |ws, _| ws.runs_on(&id)),
            RunsOn::Unknown { mine: true }
        );
        assert_eq!(threads(&opened, cx, &id), 0);

        road.mend();
        until(&opened, cx, &id, "B to say it has it", |on| {
            there(on).is_some()
        })
        .await;
        tick(&opened, cx);
        assert_eq!(threads(&opened, cx, &id), 0);
    });
}

/// Wait for `is`, the bots looking at what's due each time.
async fn ticking(
    trek: &Trek,
    cx: &mut TestAppContext,
    what: &str,
    is: impl Fn(&Workspace) -> bool,
) {
    trek.wait_until(cx, what, |trek, cx| {
        tick(trek, cx);
        trek.read(cx, |ws, _| is(ws))
    })
    .await;
}

fn control(trek: &Trek, cx: &mut TestAppContext, id: &str, pause: bool) {
    use trek_core::bots::Control;
    let control = if pause {
        Control::Pause
    } else {
        Control::Resume
    };
    trek.update(cx, |ws, cx| ws.bot_control(id, control, cx));
}

fn paused(trek: &Trek, cx: &TestAppContext, id: &str) -> bool {
    trek.read(cx, |ws, _| ws.bot(id).unwrap().paused)
}

#[test]
fn a_pause_holds_when_the_schedule_comes_back() {
    run(async |cx| {
        let trek = paired(cx).await;
        let (quill, wren) = (daily(&trek, cx, "Quill"), daily(&trek, cx, "Wren"));
        gone(&trek, cx, &quill).await;
        send(&trek, cx, &wren);
        until(&trek, cx, &wren, "B to have it", |on| there(on).is_some()).await;
        // Paused by the person at B, it comes back paused.
        let b = trek.read(cx, |ws, _| theirs(ws, &wren)).unwrap();
        control(&trek, cx, &b, true);
        trek.update(cx, |ws, cx| ws.schedule_home(&wren, cx));
        until(&trek, cx, &wren, "it back", |on| *on == RunsOn::Here).await;
        assert!(paused(&trek, cx, &wren));

        // Paused here while B is off, then run here without it.
        b_is_gone(&trek, cx);
        offline(&trek, cx).await;
        control(&trek, cx, &quill, true);
        trek.update(cx, |ws, cx| ws.schedule_home(&quill, cx));
        assert!(paused(&trek, cx, &quill), "on its way");
        trek.update(cx, |ws, cx| ws.schedule_home_now(&quill, cx));
        assert_eq!(trek.read(cx, |ws, _| ws.runs_on(&quill)), RunsOn::Here);
        assert!(paused(&trek, cx, &quill), "here");
        for id in [&quill, &wren] {
            tick(&trek, cx);
            assert_eq!(threads(&trek, cx, id), 0);
        }
    });
}

#[test]
fn a_pause_holds_when_the_other_computer_is_forgotten() {
    run(async |cx| {
        let trek = paired(cx).await;
        let id = daily(&trek, cx, "Quill");
        gone(&trek, cx, &id).await;
        b_is_gone(&trek, cx);
        offline(&trek, cx).await;
        control(&trek, cx, &id, true);
        trek.update(cx, |ws, cx| ws.forget_machine(B, cx));
        trek.update(cx, |ws, cx| ws.schedule_home_now(&id, cx));
        assert_eq!(trek.read(cx, |ws, _| ws.runs_on(&id)), RunsOn::Here);
        tick(&trek, cx);
        assert!(paused(&trek, cx, &id));
        assert_eq!(threads(&trek, cx, &id), 0);
    });
}

#[test]
fn a_pause_holds_when_the_bot_is_removed_there() {
    run(async |cx| {
        let trek = paired(cx).await;
        let id = daily(&trek, cx, "Quill");
        let lost = |ws: &Workspace| matches!(ws.runs_on(&id), RunsOn::Lost { .. });
        for by_b in [false, true] {
            let b = gone(&trek, cx, &id).await;
            control(&trek, cx, if by_b { &b } else { &id }, true);
            ticking(&trek, cx, "both to know of the pause", |ws| {
                there(&ws.runs_on(&id)).is_some_and(|t| t.paused && !t.telling)
            })
            .await;
            trek.update(cx, |ws, cx| ws.bot_remove(&b, cx));
            ticking(&trek, cx, "word that B hasn't got it", lost).await;
            assert!(paused(&trek, cx, &id));
            trek.update(cx, |ws, cx| ws.schedule_home(&id, cx));
            tick(&trek, cx);
            assert!(paused(&trek, cx, &id));
            assert_eq!(threads(&trek, cx, &id), 0);
            control(&trek, cx, &id, false);
        }

        // Nobody can resume it there any more, so it's resumed here.
        let b = gone(&trek, cx, &id).await;
        control(&trek, cx, &b, true);
        trek.update(cx, |ws, cx| ws.bot_remove(&b, cx));
        ticking(&trek, cx, "word that B hasn't got it", lost).await;
        control(&trek, cx, &id, false);
        trek.update(cx, |ws, cx| ws.schedule_home(&id, cx));
        assert!(!paused(&trek, cx, &id));
    });
}

#[test]
fn a_pause_that_isnt_saved_isnt_shown_and_one_that_is_holds() {
    run(async |cx| {
        let db = common::new_project("full").join("trek.sqlite");
        let trek = open(cx);
        let store = trek_core::store::Store::open(&db).unwrap();
        store.ensure_project(&trek.project).unwrap();
        let settings = trek.read(cx, |ws, _| ws.settings.clone());
        let (ws, root, window) = common::launch(cx, store, settings);
        let project = trek.project.clone();
        let trek = Trek {
            ws,
            root,
            window,
            project,
        };
        let link = serve_as_machine_b(&trek, cx);
        pair(&trek, cx, link).await;
        let id = daily(&trek, cx, "Quill");
        let b = gone(&trek, cx, &id).await;
        let disk = rusqlite::Connection::open(&db).unwrap();
        disk.execute_batch(
            "CREATE TRIGGER no_room BEFORE INSERT ON schedules BEGIN SELECT RAISE(ABORT, 'full'); END;",
        )
        .unwrap();
        for bot in [&id, &b] {
            control(&trek, cx, bot, true);
            assert!(!paused(&trek, cx, bot), "B would run on");
        }
        disk.execute_batch("DROP TRIGGER no_room;").unwrap();

        // The bot's own file may have missed what the person at B said, as when power is lost.
        control(&trek, cx, &b, true);
        trek.update(cx, |ws, _| {
            let b = ws.bots.bots.iter_mut().find(|x| x.id == b).unwrap();
            b.paused = false;
        });
        tick(&trek, cx);
        assert_eq!(threads(&trek, cx, &b), 0);
        assert!(paused(&trek, cx, &b));
    });
}

/// Bot `id`'s runs last until the returned file exists, and then say what to remember.
fn held_up(trek: &Trek, cx: &mut TestAppContext, id: &str) -> std::path::PathBuf {
    let dir = new_project("schedule-scene");
    let (scene, go) = (dir.join("scene.txt"), dir.join("go"));
    let script = format!(
        "hold {}\nsay Done.\\nRemember: the slow test is checkout",
        go.display()
    );
    std::fs::write(&scene, script).unwrap();
    trek.update(cx, |ws, _| {
        let b = (ws.bots.bots.iter_mut()).find(|b| b.id == id).unwrap();
        b.trek.as_mut().unwrap().routine = format!("mock:scene {}", scene.display());
    });
    go
}

/// B's bot for `id`, with a run of it under way: that bot and the run's thread.
async fn running(trek: &Trek, cx: &mut TestAppContext, id: &str) -> (String, String) {
    let b = gone(trek, cx, id).await;
    tick(trek, cx);
    let run = trek.read(cx, |ws, _| {
        ws.bot(&b).unwrap().trek.as_ref().unwrap().threads[0].clone()
    });
    trek.wait(cx, "its run to be under way", |ws| ws.turn_running(&run))
        .await;
    (b, run)
}

fn notes(trek: &Trek, cx: &TestAppContext, id: &str) -> Vec<String> {
    trek.read(cx, |ws, _| ws.bot_memory(id).texts())
}

#[test]
fn a_run_under_way_ends_there_after_the_schedule_came_back() {
    run(async |cx| {
        let trek = paired(cx).await;
        let id = daily(&trek, cx, "Quill");
        let go = held_up(&trek, cx, &id);
        let (b, run) = running(&trek, cx, &id).await;
        ticking(&trek, cx, "word of the run", |ws| {
            there(&ws.runs_on(&id)).is_some_and(|t| t.runs.len() == 1)
        })
        .await;

        trek.update(cx, |ws, cx| ws.schedule_home(&id, cx));
        trek.read(cx, |ws, _| {
            assert!(matches!(ws.runs_on(&id), RunsOn::Returning { .. }));
            assert_eq!(ws.schedule_runs(&id), [local_id(B, &run)], "on its way too");
        });
        until(&trek, cx, &id, "it back", |on| *on == RunsOn::Here).await;
        for _ in 0..3 {
            tick(&trek, cx);
        }
        assert_eq!(
            (threads(&trek, cx, &id), threads(&trek, cx, &b)),
            (0, 1),
            "that run was today's, and there's no other"
        );
        assert!(trek.read(cx, |ws, _| ws.turn_running(&run)), "it goes on");
        // It's still in the bot's chat here.
        let listed = trek.read(cx, |ws, _| {
            ws.bot(&id)
                .unwrap()
                .trek
                .as_ref()
                .unwrap()
                .ran_there
                .clone()
        });
        assert_eq!(listed, [local_id(B, &run)]);

        std::fs::write(&go, "").unwrap();
        ticking(&trek, cx, "B's bot to go", |ws| ws.bot(&b).is_none()).await;
        trek.read(cx, |ws, _| {
            assert_eq!(ws.thread(&run).unwrap().run_state, RunState::Idle);
        });
        trek.wait(cx, "its end to show here", |ws| {
            let row = ws.thread(&local_id(B, &run)).expect("listed here");
            row.run_state == RunState::Idle
        })
        .await;
        // Learned after it was back, and home all the same.
        assert_eq!(notes(&trek, cx, &id), ["the slow test is checkout"]);
    });
}

#[test]
fn a_run_under_way_ends_there_when_its_bot_or_the_pairing_goes() {
    run(async |cx| {
        let trek = paired(cx).await;
        // Its bot is removed here.
        let id = daily(&trek, cx, "Quill");
        let go = held_up(&trek, cx, &id);
        let (b, run) = running(&trek, cx, &id).await;
        trek.update(cx, |ws, cx| ws.bot_remove(&id, cx));
        for _ in 0..3 {
            tick(&trek, cx);
        }
        assert!(trek.read(cx, |ws, _| ws.turn_running(&run)));
        assert_eq!(threads(&trek, cx, &b), 1);
        std::fs::write(&go, "").unwrap();
        ticking(&trek, cx, "B's bot to go", |ws| ws.bot(&b).is_none()).await;
        assert!(trek.read(cx, |ws, _| ws.thread(&run).is_some()));

        // Unpaired at B: what it learned there is nowhere else, so its bot stays with it.
        let id = daily(&trek, cx, "Wren");
        let go = held_up(&trek, cx, &id);
        send(&trek, cx, &id);
        until(&trek, cx, &id, "B to have it", |on| there(on).is_some()).await;
        let b = trek.read(cx, |ws, _| theirs(ws, &id)).unwrap();
        tick(&trek, cx);
        let device = trek.read(cx, |ws, _| {
            (ws.store.schedules().unwrap().into_iter())
                .find_map(|(key, _)| key.strip_prefix("allowed:").map(str::to_string))
                .expect("the yes is kept")
        });
        trek.update(cx, |ws, cx| ws.revoke_device(&device, cx));
        for _ in 0..3 {
            tick(&trek, cx);
        }
        assert!(matches!(
            trek.read(cx, |ws, _| ws.runs_on(&b)),
            RunsOn::From { ending: true, .. }
        ));
        std::fs::write(&go, "").unwrap();
        ticking(&trek, cx, "it to be B's own", |ws| {
            ws.runs_on(&b) == RunsOn::Here
        })
        .await;
        assert_eq!(notes(&trek, cx, &b), ["the slow test is checkout"]);
        tick(&trek, cx);
        assert_eq!(threads(&trek, cx, &b), 1, "it has no schedule");
    });
}

#[test]
fn what_it_learned_there_comes_home_and_nothing_learned_here_goes() {
    run(async |cx| {
        let trek = paired(cx).await;
        let (quill, wren) = (daily(&trek, cx, "Quill"), daily(&trek, cx, "Wren"));
        let add = |cx: &mut TestAppContext, id: &str, text: &str| {
            trek.update(cx, |ws, cx| ws.bot_memory_add(id, text, cx));
        };
        add(cx, &quill, "tabs, not spaces");
        add(cx, &wren, "tabs, not spaces");
        let b = gone(&trek, cx, &quill).await;
        send(&trek, cx, &wren);
        until(&trek, cx, &wren, "B to have it", |on| there(on).is_some()).await;
        let c = trek.read(cx, |ws, _| theirs(ws, &wren)).unwrap();
        add(cx, &b, "the slow test is checkout");
        add(cx, &c, "the slow test is checkout");
        // What B forgot goes here too, unless something was learned here meanwhile.
        for bot in [&b, &c] {
            trek.update(cx, |ws, cx| {
                let m = ws.bot_memory(bot);
                let tabs = m.notes.iter().find(|n| n.text.starts_with("tabs")).unwrap();
                ws.bot_memory_forget(bot, &tabs.id, cx);
            });
        }
        add(cx, &wren, "releases go out on Thursdays");
        for id in [&quill, &wren] {
            trek.update(cx, |ws, cx| ws.schedule_home(id, cx));
            until(&trek, cx, id, "it back", |on| *on == RunsOn::Here).await;
        }
        trek.wait(cx, "B's bots gone", |ws| {
            ws.bot(&b).is_none() && ws.bot(&c).is_none()
        })
        .await;
        assert_eq!(notes(&trek, cx, &quill), ["the slow test is checkout"]);
        assert_eq!(
            notes(&trek, cx, &wren),
            [
                "releases go out on Thursdays",
                "tabs, not spaces",
                "the slow test is checkout"
            ]
        );
    });
}

#[test]
fn an_older_trek_that_takes_no_notes_leaves_them_there() {
    run(async |cx| {
        let trek = paired(cx).await;
        let (quill, wren) = (daily(&trek, cx, "Quill"), daily(&trek, cx, "Wren"));
        let b = gone(&trek, cx, &quill).await;
        send(&trek, cx, &wren);
        until(&trek, cx, &wren, "B to have it", |on| there(on).is_some()).await;
        let c = trek.read(cx, |ws, _| theirs(ws, &wren)).unwrap();
        trek.update(cx, |ws, cx| {
            ws.bot_memory_add(&b, "the slow test is checkout", cx)
        });
        // What that Trek would send, once it has them back.
        let client = trek.read(cx, |ws, _| ws.machines.get(B).unwrap().client.clone());
        let client = client.expect("connected");
        let said = Arc::new(Mutex::new(vec![]));
        let rows = trek.read(cx, |ws, _| ws.store.schedules().unwrap());
        for id in [&quill, &wren] {
            let of = format!("sent:{id}:");
            let move_id = (rows.iter())
                .find_map(|(k, _)| k.strip_prefix(&of))
                .unwrap()
                .to_string();
            let (client, said) = (client.clone(), said.clone());
            trek_core::runtime().spawn(async move {
                let done = tr::ScheduleWhat::Done {
                    move_id,
                    notes: None,
                };
                let heard = client.schedule(done).await;
                said.lock().unwrap().push(heard.ok());
            });
        }
        trek.wait_until(cx, "both answers", |_, _| said.lock().unwrap().len() == 2)
            .await;
        let done = Some(tr::ScheduleReply::Done);
        assert_eq!(*said.lock().unwrap(), [done.clone(), done]);
        trek.read(cx, |ws, _| {
            assert!(ws.bot(&c).is_none(), "it learned nothing");
            assert_eq!(ws.runs_on(&b), RunsOn::Here, "B's own now");
            let said = ws.bots.log(&b).unwrap().activity.last().unwrap();
            assert!(said.text.contains("in its memory"), "{}", said.text);
        });
        assert_eq!(notes(&trek, cx, &b), ["the slow test is checkout"]);
        tick(&trek, cx);
        assert_eq!(threads(&trek, cx, &b), 0, "with no schedule");
    });
}

#[test]
fn a_pause_by_the_person_there_is_theirs_to_lift() {
    run(async |cx| {
        let trek = paired(cx).await;
        let id = daily(&trek, cx, "Quill");
        let b = gone(&trek, cx, &id).await;
        let (heard, _sub) = listen(&trek, cx);
        control(&trek, cx, &b, true);
        // Before anyone here knows of it.
        control(&trek, cx, &id, true);
        control(&trek, cx, &id, false);
        until(&trek, cx, &id, "word that it's paused there", |on| {
            there(on).is_some_and(|t| t.paused && t.held && !t.telling)
        })
        .await;
        assert!(paused(&trek, cx, &b));
        // And after.
        control(&trek, cx, &id, false);
        tick(&trek, cx);
        assert!(paused(&trek, cx, &b) && paused(&trek, cx, &id));
        let said = heard.lock().unwrap().toasts.last().cloned();
        assert_eq!(
            said.as_deref(),
            Some("It was paused on Machine B. Resume it there.")
        );
        control(&trek, cx, &b, false);
        ticking(&trek, cx, "it to go on here too", |ws| {
            there(&ws.runs_on(&id)).is_some_and(|t| !t.paused && !t.held)
        })
        .await;
        assert!(!paused(&trek, cx, &id));
    });
}

#[test]
fn the_yes_ends_when_the_person_there_removes_the_bot() {
    run(async |cx| {
        let trek = paired(cx).await;
        let id = daily(&trek, cx, "Quill");
        let b = gone(&trek, cx, &id).await;
        trek.update(cx, |ws, cx| ws.bot_remove(&b, cx));
        ticking(&trek, cx, "word that B hasn't got it", |ws| {
            matches!(ws.runs_on(&id), RunsOn::Lost { .. })
        })
        .await;
        trek.update(cx, |ws, cx| ws.schedule_home(&id, cx));
        send(&trek, cx, &id);
        question(&trek, cx).await;
        assert!(matches!(
            trek.read(cx, |ws, _| ws.runs_on(&id)),
            RunsOn::Asking { .. }
        ));
    });
}

#[test]
fn the_question_takes_no_click_in_its_first_moment() {
    run(async |cx| {
        let trek = paired(cx).await;
        let id = daily(&trek, cx, "Quill");
        for button in ["schedules-not-now", "schedules-allow"] {
            send(&trek, cx, &id);
            question(&trek, cx).await;
            let q = trek.read(cx, |ws, _| ws.schedule_question()).unwrap();
            let ws = trek.ws.clone();
            trek.window(cx, |window, cx| {
                trek_app::bots::runs_on::question(&ws, q, window, cx)
            });
            assert!(trek.visible(cx, button));
            trek.click(cx, button);
            assert!(
                trek.read(cx, |ws, _| ws.schedule_question()).is_some(),
                "{button}: a click as it comes up answers nothing"
            );
            cx.executor().advance_clock(trek_app::ui::QUESTION_SETTLES);
            trek.click(cx, button);
            assert_eq!(trek.read(cx, |ws, _| ws.schedule_question()), None);
            if button == "schedules-not-now" {
                until(&trek, cx, &id, "the no", |on| *on == RunsOn::Here).await;
            }
        }
        until(&trek, cx, &id, "B to have it", |on| there(on).is_some()).await;
    });
}

#[test]
fn a_no_holds_until_its_sent_again_and_one_question_comes_at_a_time() {
    run(async |cx| {
        let trek = paired(cx).await;
        let (quill, wren) = (daily(&trek, cx, "Quill"), daily(&trek, cx, "Wren"));
        send(&trek, cx, &quill);
        question(&trek, cx).await;
        let first = trek.read(cx, |ws, _| ws.schedule_question()).unwrap();
        send(&trek, cx, &wren);
        until(&trek, cx, &wren, "it to wait", |on| {
            matches!(on, RunsOn::Asking { .. })
        })
        .await;
        assert_eq!(
            trek.read(cx, |ws, _| ws.schedule_question()).as_ref(),
            Some(&first),
            "the other one's waits"
        );
        say(&trek, cx, false);
        // On the disk, so Trek closed there before the answer is heard still says no.
        let kept = trek.read(cx, |ws, _| ws.store.schedules().unwrap());
        assert!(kept.iter().any(|(k, _)| k.starts_with("no:")), "{kept:?}");
        until(&trek, cx, &quill, "it to stay here", |on| {
            *on == RunsOn::Here
        })
        .await;
        question(&trek, cx).await;
        let second = trek.read(cx, |ws, _| ws.schedule_question()).unwrap();
        assert_eq!((first.bot.as_str(), second.bot.as_str()), ("Quill", "Wren"));

        // Taken back while the question is on screen: a yes to it means nothing any more.
        trek.update(cx, |ws, cx| ws.schedule_home(&wren, cx));
        trek.wait(cx, "the question gone", |ws| {
            ws.schedule_question().is_none()
        })
        .await;
        trek.update(cx, |ws, cx| ws.schedule_answer(&second, true, cx));
        let kept = trek.read(cx, |ws, _| ws.store.schedules().unwrap());
        assert!(!kept.iter().any(|(k, _)| k.starts_with("allowed:")));
        send(&trek, cx, &quill);
        question(&trek, cx).await;
    });
}

#[test]
fn more_access_than_was_agreed_to_is_asked_about_again() {
    run(async |cx| {
        use trek_core::HandHolding::{Auto, Supervised};
        use trek_core::bots::access::Access;
        let trek = paired(cx).await;
        let bots = ["Quill", "Wren", "Finch"].map(|name| daily(&trek, cx, name));
        for (id, level) in bots.iter().zip([Supervised, Auto, Supervised]) {
            trek.update(cx, |ws, cx| {
                let access = Access {
                    level,
                    ..Default::default()
                };
                ws.bot_set_access(id, access, cx)
            });
        }
        send(&trek, cx, &bots[0]);
        question(&trek, cx).await;
        let q = trek.read(cx, |ws, _| ws.schedule_question()).unwrap();
        assert_eq!(
            (q.access, q.agent),
            (Supervised, common::mock().display_name())
        );
        say(&trek, cx, true);
        until(&trek, cx, &bots[0], "B to have it", |on| {
            there(on).is_some()
        })
        .await;
        send(&trek, cx, &bots[1]);
        question(&trek, cx).await;
        let q = trek.read(cx, |ws, _| ws.schedule_question()).unwrap();
        assert_eq!((q.bot.as_str(), q.access), ("Wren", Auto));
        say(&trek, cx, true);
        // As much or less goes on that yes.
        send(&trek, cx, &bots[2]);
        for id in &bots[1..] {
            until(&trek, cx, id, "B to have it", |on| there(on).is_some()).await;
        }
    });
}

#[test]
fn a_problem_there_is_said_as_its_own_and_once() {
    run(async |cx| {
        let trek = paired(cx).await;
        let id = daily(&trek, cx, "Quill");
        let b = gone(&trek, cx, &id).await;
        trek.update(cx, |ws, _| {
            (ws.bots.bots.iter_mut())
                .find(|x| x.id == b)
                .unwrap()
                .paused = true;
        });
        let why = "Machine B: It isn't signed in.";
        for _ in 0..2 {
            trek.update(cx, |ws, _| {
                ws.bots
                    .errors
                    .insert(b.clone(), "It isn't signed in.".into())
            });
            ticking(&trek, cx, "its problem here", |ws| {
                ws.bots.errors.get(&id).is_some_and(|e| *e == why)
            })
            .await;
            trek.update(cx, |ws, _| ws.bots.errors.remove(&b));
            ticking(&trek, cx, "it mended", |ws| {
                !ws.bots.errors.contains_key(&id)
            })
            .await;
        }
        let said = trek.read(cx, |ws, _| {
            let log = ws.bots.log(&id).unwrap();
            log.activity.iter().filter(|e| e.failed).count()
        });
        assert_eq!(said, 1);
    });
}

fn remember(trek: &Trek, cx: &mut TestAppContext, id: &str, text: &str) {
    trek.update(cx, |ws, cx| ws.bot_memory_add(id, text, cx));
}

#[test]
fn what_was_all_forgotten_there_is_forgotten_here_too() {
    run(async |cx| {
        let trek = paired(cx).await;
        let id = daily(&trek, cx, "Quill");
        remember(&trek, cx, &id, "tabs, not spaces");
        let b = gone(&trek, cx, &id).await;
        assert_eq!(notes(&trek, cx, &b), ["tabs, not spaces"]);
        trek.update(cx, |ws, cx| {
            let note = ws.bot_memory(&b).notes[0].id.clone();
            ws.bot_memory_forget(&b, &note, cx);
            ws.schedule_home(&id, cx);
        });
        until(&trek, cx, &id, "it back", |on| *on == RunsOn::Here).await;
        trek.wait(cx, "B's bot gone", |ws| ws.bot(&b).is_none())
            .await;
        assert!(notes(&trek, cx, &id).is_empty());
    });
}

/// Where bot `id`'s notes are kept.
fn notes_file(id: &str) -> std::path::PathBuf {
    let of: String = id.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    (trek_core::bots::store::dir().join("memory")).join(format!("{of}.json"))
}

/// The bot comes home from B, where Trek was opened again with `file` where its notes were (none at
/// all: no file), and it has learned `since` then.
fn comes_home_from_where_its_notes_are_lost(file: Option<&'static str>, since: &'static [&str]) {
    run(async |cx| {
        let trek = paired(cx).await;
        let id = daily(&trek, cx, "Quill");
        remember(&trek, cx, &id, "tabs, not spaces");
        let b = gone(&trek, cx, &id).await;
        let at = notes_file(&b);
        assert!(at.is_file());
        match file {
            Some(text) => std::fs::write(&at, text).unwrap(),
            None => std::fs::remove_file(&at).unwrap(),
        }
        // B, opened again.
        let trek = again(&trek, cx);
        trek.update(cx, |ws, cx| ws.bots_ensure(cx));
        for text in since {
            remember(&trek, cx, &b, text);
        }
        let link = serve_as_machine_b(&trek, cx);
        pair(&trek, cx, link).await;
        trek.update(cx, |ws, cx| ws.schedule_home(&id, cx));
        ticking(&trek, cx, "it back", |ws| ws.runs_on(&id) == RunsOn::Here).await;
        ticking(&trek, cx, "B to be done with it", |ws| {
            ws.bot(&b).is_none() || ws.runs_on(&b) == RunsOn::Here
        })
        .await;
        assert_eq!(notes(&trek, cx, &id), ["tabs, not spaces"]);
        assert!(
            trek.read(cx, |ws, _| ws.bot(&b).is_some()),
            "what it learned there is nowhere else"
        );
        assert_eq!(notes(&trek, cx, &b), since);
    });
}

#[test]
fn notes_that_cant_be_read_there_are_not_taken_for_forgotten() {
    comes_home_from_where_its_notes_are_lost(Some("{half a no"), &[]);
}

#[test]
fn notes_in_a_file_with_nothing_in_it_are_not_taken_for_forgotten() {
    comes_home_from_where_its_notes_are_lost(Some(""), &["the tests are slow"]);
}

#[test]
fn notes_whose_file_is_gone_are_not_taken_for_forgotten() {
    comes_home_from_where_its_notes_are_lost(None, &[]);
}

#[test]
fn stopped_as_it_forgets_the_bot_the_other_computer_still_has_its_notes() {
    run(async |cx| {
        let trek = open(cx);
        let mut link = serve_as_machine_b(&trek, cx);
        let road = Road::to(&mut link);
        pair(&trek, cx, link).await;
        let id = daily(&trek, cx, "Quill");
        remember(&trek, cx, &id, "tabs, not spaces");
        let b = gone(&trek, cx, &id).await;
        // What the other computer asks is asked here, one by one.
        road.cut();
        offline(&trek, cx).await;
        let rows = trek.read(cx, |ws, _| ws.store.schedules().unwrap());
        let find = |start: &str| {
            (rows.iter())
                .find_map(|(k, _)| k.strip_prefix(start))
                .unwrap()
                .to_string()
        };
        let (move_id, device) = (find(&format!("sent:{id}:")), find("allowed:"));
        let done = |trek: &Trek, cx: &mut TestAppContext| {
            let (reply, mut said) = tokio::sync::oneshot::channel();
            let what = tr::ScheduleWhat::Done {
                move_id: move_id.clone(),
                notes: Some(String::new()),
            };
            let from = device.clone();
            let req = tr::ScheduleRequest { what, from };
            trek.update(cx, |ws, cx| {
                ws.remote_request(tr::HostRequest::Schedule { req, reply }, cx)
            });
            said.try_recv().unwrap()
        };
        // Its list of bots can't be saved without the bot, and Trek stops there.
        let list = trek_core::bots::store::dir().join("bots.json");
        let kept = list.with_extension("kept");
        std::fs::rename(&list, &kept).unwrap();
        std::fs::create_dir_all(list.join("in the way")).unwrap();
        assert!(done(&trek, cx).is_err());
        assert!(notes_file(&b).is_file(), "the bot may be back");
        std::fs::remove_dir_all(&list).unwrap();
        std::fs::rename(&kept, &list).unwrap();

        // Asked again: it has nothing new to say of the notes, and is done with the bot.
        let trek = again(&trek, cx);
        trek.update(cx, |ws, cx| ws.bots_ensure(cx));
        assert_eq!(notes(&trek, cx, &b), ["tabs, not spaces"]);
        let said = done(&trek, cx);
        assert!(matches!(said, Ok(tr::ScheduleReply::Done)), "{said:?}");
        assert!(trek.read(cx, |ws, _| ws.bot(&b).is_none()));
        assert!(!notes_file(&b).exists());
        assert_eq!(notes(&trek, cx, &id), ["tabs, not spaces"]);
    });
}

#[test]
fn notes_nobody_had_read_yet_there_are_not_taken_for_forgotten_either() {
    run(async |cx| {
        let trek = paired(cx).await;
        let id = daily(&trek, cx, "Quill");
        remember(&trek, cx, &id, "tabs, not spaces");
        let b = gone(&trek, cx, &id).await;
        let of_b: String = b.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
        let file = (trek_core::bots::store::dir().join("memory")).join(format!("{of_b}.json"));
        std::fs::write(&file, "{half a no").unwrap();
        // B, opened again, and nothing has asked for the bot since.
        let trek = again(&trek, cx);
        trek.update(cx, |ws, cx| ws.bots_ensure(cx));
        let _link = serve_as_machine_b(&trek, cx);
        let of = format!("sent:{id}:");
        let rows = trek.read(cx, |ws, _| ws.store.schedules().unwrap());
        let find = |start: &str| {
            (rows.iter())
                .find_map(|(k, _)| k.strip_prefix(start))
                .unwrap()
                .to_string()
        };
        let (move_id, device) = (find(&of), find("allowed:"));
        let (reply, mut said) = tokio::sync::oneshot::channel();
        let req = tr::ScheduleRequest {
            what: tr::ScheduleWhat::Back { move_id },
            from: device.clone(),
        };
        trek.update(cx, |ws, cx| {
            ws.remote_request(tr::HostRequest::Schedule { req, reply }, cx)
        });
        let said = said.try_recv().unwrap();
        let Ok(tr::ScheduleReply::Held(held)) = said else {
            panic!("{said:?}");
        };
        assert_eq!(held.memory, None);
        trek.update(cx, |ws, cx| ws.revoke_device(&device, cx));
        assert!(trek.read(cx, |ws, _| ws.bot(&b).is_some()));
    });
}

#[test]
fn a_bot_whose_notes_nobody_had_read_yet_stays_when_its_schedule_ends() {
    run(async |cx| {
        let trek = paired(cx).await;
        let id = daily(&trek, cx, "Quill");
        remember(&trek, cx, &id, "tabs, not spaces");
        let b = gone(&trek, cx, &id).await;
        let of_b: String = b.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
        let file = (trek_core::bots::store::dir().join("memory")).join(format!("{of_b}.json"));
        std::fs::write(&file, "{half a no").unwrap();
        let trek = again(&trek, cx);
        trek.update(cx, |ws, cx| ws.bots_ensure(cx));
        let _link = serve_as_machine_b(&trek, cx);
        let rows = trek.read(cx, |ws, _| ws.store.schedules().unwrap());
        let device = (rows.iter())
            .find_map(|(k, _)| k.strip_prefix("allowed:"))
            .unwrap();
        trek.update(cx, |ws, cx| ws.revoke_device(device, cx));
        assert!(trek.read(cx, |ws, _| ws.bot(&b).is_some()));
        assert!(file.is_file());
    });
}

#[test]
fn run_now_there_is_the_run_that_was_due() {
    run(async |cx| {
        let trek = paired(cx).await;
        let id = daily(&trek, cx, "Quill");
        let b = gone(&trek, cx, &id).await;
        trek.update(cx, |ws, cx| {
            ws.bot_control(&b, trek_core::bots::Control::RunNow, cx)
        });
        trek.wait(cx, "its run to end", |ws| {
            let t = ws.bot(&b).unwrap().trek.as_ref().unwrap();
            (t.threads.first()).is_some_and(|r| !ws.turn_running(r))
        })
        .await;
        for _ in 0..3 {
            tick(&trek, cx);
        }
        assert_eq!(
            (threads(&trek, cx, &id), threads(&trek, cx, &b)),
            (0, 1),
            "here, there"
        );
    });
}

#[test]
fn asked_again_with_more_than_it_takes_it_still_says_that_it_has_it() {
    run(async |cx| {
        let trek = paired(cx).await;
        let id = daily(&trek, cx, "Quill");
        gone(&trek, cx, &id).await;
        let (client, project_id, rows) = trek.read(cx, |ws, _| {
            let m = ws.machines.get(B).unwrap();
            let project = m.projects.first().unwrap().id.clone();
            (
                m.client.clone().expect("connected"),
                project,
                ws.store.schedules().unwrap(),
            )
        });
        let of = format!("sent:{id}:");
        let taken = (rows.iter())
            .find_map(|(k, _)| k.strip_prefix(&of))
            .unwrap()
            .to_string();
        let take = |move_id: &str| {
            tr::ScheduleWhat::Take(Box::new(tr::ScheduleTake {
                ask: tr::ScheduleAsk {
                    move_id: move_id.into(),
                    computer: "A".into(),
                    name: "Quill".into(),
                    bot: id.clone(),
                    schedule: "daily 00:00".into(),
                    project_id: project_id.clone(),
                    agent: common::mock().key(),
                    access: tr::Access::Supervised,
                    now: trek_core::store::now_ms(),
                },
                zone: "Europe/Berlin".into(),
                last_run: 0,
                // As a later Trek there may allow, or a longer one typed since.
                routine: "x".repeat(tr::MAX_SCHEDULE_TEXT + 1),
                role: String::new(),
                instructions: String::new(),
                memory: vec![],
                look: None,
                model: None,
                effort: None,
                worktree: false,
                paused: false,
                rules: vec![],
            }))
        };
        let said = Arc::new(Mutex::new(vec![]));
        for move_id in [taken.as_str(), "0b9f3a52-6f0e-4c57-9d1c-2f1f4a7f1e11"] {
            let (client, heard, what) = (client.clone(), said.clone(), take(move_id));
            let before = said.lock().unwrap().len();
            trek_core::runtime().spawn(async move {
                let answer = client.schedule(what).await;
                heard.lock().unwrap().push(answer);
            });
            trek.wait_until(cx, "its answer", |_, _| said.lock().unwrap().len() > before)
                .await;
        }
        let said = said.lock().unwrap();
        assert!(
            matches!(&said[0], Ok(tr::ScheduleReply::Held(h)) if h.here && h.move_id == taken),
            "{:?}",
            said[0].as_ref().err()
        );
        assert!(said[1].is_err(), "a new one is refused");
    });
}

/// Trek stays in the background, and B sleeps: a run that's due there has it looked for, one that
/// was missed long ago doesn't.
#[test]
fn a_sleeping_computer_is_looked_for_when_a_schedule_there_is_due() {
    use chrono::Timelike;
    for due in [true, false] {
        run(async |cx| {
            let trek = open(cx);
            let mut link = serve_as_machine_b(&trek, cx);
            let way = through_a_way(&mut link);
            pair(&trek, cx, link).await;
            let id = daily(&trek, cx, "Quill");
            let ago = chrono::Duration::hours(if due { 0 } else { 12 });
            let time = chrono::Local::now() - ago;
            trek.update(cx, |ws, _| {
                let bot = ws.bots.bots.iter_mut().find(|b| b.id == id).unwrap();
                bot.trek.as_mut().unwrap().schedule = Some(Schedule::Day {
                    hour: time.hour() as _,
                    minute: time.minute() as _,
                });
            });
            gone(&trek, cx, &id).await;
            trek.update(cx, |ws, _| ws.system_sleeps());
            trek.wait(cx, "B asleep", |ws| {
                let b = ws.machines.get(B).unwrap();
                !b.reachable() && b.wake.slept_at.is_some()
            })
            .await;
            looked_for_if_something_waits(&trek, cx, B, &way, due, async |cx| tick(&trek, cx))
                .await;
        });
    }
}
