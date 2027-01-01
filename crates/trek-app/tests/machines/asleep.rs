//! A machine that Windows pauses while it sleeps (`docs/MULTI-MACHINE.md`, "Asleep, or paused"): it
//! says so beforehand, and a few seconds awake in the middle don't count as back.

use super::*;
use trek_remote::client::Event;

const M: &str = "studio";

/// The scripted machine M, which says `power` of itself in each snapshot, paired here.
async fn paired_with(
    trek: &Trek,
    cx: &mut TestAppContext,
    power: Option<tr::Power>,
) -> (tr::RemoteHandle, Arc<Mutex<Option<tr::Power>>>) {
    let says = Arc::new(Mutex::new(power));
    let said = says.clone();
    let (link, machine) = scripted_saying(
        "Studio",
        &[tr::feature::MACHINES],
        |_, _| {},
        move |s| s.power = *said.lock().unwrap(),
    );
    pair_scripted(trek, cx, M, link).await;
    trek.wait(cx, "its first snapshot", |ws| {
        ws.machines.get(M).is_some_and(|m| !m.agents.is_empty())
    })
    .await;
    (machine, says)
}

fn on_battery() -> Option<tr::Power> {
    Some(tr::Power {
        pauses: true,
        on_battery: true,
    })
}

fn plugged_in() -> Option<tr::Power> {
    Some(tr::Power {
        pauses: true,
        on_battery: false,
    })
}

fn note(trek: &Trek, cx: &TestAppContext) -> Option<String> {
    trek.read(cx, |ws, _| {
        let m = ws.machines.get(M).unwrap();
        machines::offline_note(m, &ws.machines.here)
    })
}

fn reachable(trek: &Trek, cx: &TestAppContext) -> bool {
    trek.read(cx, |ws, _| ws.machines.get(M).unwrap().reachable())
}

/// It says it's going to sleep, and is heard.
async fn sleeps(trek: &Trek, cx: &mut TestAppContext, machine: &tr::RemoteHandle) {
    machine.push(tr::HostEvent::GoingToSleep {
        power: on_battery(),
    });
    trek.wait(cx, "it to be asleep", |ws| {
        !ws.machines.get(M).unwrap().reachable()
    })
    .await;
}

/// It says it's going to sleep with this `power`, and that's heard: what it says next is.
async fn says_it_sleeps(
    trek: &Trek,
    cx: &mut TestAppContext,
    machine: &tr::RemoteHandle,
    power: Option<tr::Power>,
) {
    machine.push(tr::HostEvent::GoingToSleep { power });
    machine.push(tr::HostEvent::Snapshot(tr::Snapshot {
        full_access: true,
        power,
        ..Default::default()
    }));
    trek.wait(cx, "what it said after that", |ws| {
        ws.machines.get(M).unwrap().full_access
    })
    .await;
}

fn event(trek: &Trek, cx: &mut TestAppContext, event: Event) {
    trek.update(cx, |ws, cx| ws.machine_event(M, event, cx));
}

fn drops(trek: &Trek, cx: &mut TestAppContext) {
    let gone = Event::Disconnected {
        reason: "no answer".into(),
    };
    event(trek, cx, gone);
}

fn connects(trek: &Trek, cx: &mut TestAppContext) {
    let paired = trek.read(cx, |ws, _| ws.machines.get(M).unwrap().entry.paired.clone());
    let back = Event::Connected {
        route: paired.routes[0].clone(),
        paired,
        newly_paired: false,
    };
    event(trek, cx, back);
}

fn pass(cx: &mut TestAppContext, secs: u64) {
    cx.executor().advance_clock(Duration::from_secs(secs));
    cx.run_until_parked();
}

#[test]
fn a_machine_asleep_on_battery_says_to_press_a_key_on_it() {
    run(async |cx| {
        let trek = open(cx);
        let (machine, _) = paired_with(&trek, cx, on_battery()).await;
        assert!(reachable(&trek, cx));
        assert_eq!(note(&trek, cx), None);

        sleeps(&trek, cx, &machine).await;
        let asleep = note(&trek, cx).expect("it's asleep");
        assert!(asleep.starts_with("Went to sleep at "), "{asleep}");
        assert!(
            asleep.ends_with(
                "Windows pauses Trek while it sleeps on battery. Press a key on it to go on."
            ),
            "{asleep}"
        );
        drops(&trek, cx);
        assert_eq!(note(&trek, cx), Some(asleep), "the same words as it drops");
    });
}

/// Windows ran Trek for six seconds in the middle of a sleep.
#[test]
fn a_moment_awake_in_the_middle_of_a_sleep_is_not_back() {
    run(async |cx| {
        let trek = open(cx);
        let (machine, _) = paired_with(&trek, cx, on_battery()).await;
        sleeps(&trek, cx, &machine).await;
        let asleep = note(&trek, cx);
        drops(&trek, cx);
        connects(&trek, cx);
        pass(cx, 6);
        assert!(!reachable(&trek, cx));
        assert_eq!(note(&trek, cx), asleep);
        drops(&trek, cx);
        pass(cx, 60);
        assert!(!reachable(&trek, cx), "what was asked then ended with it");
        assert_eq!(note(&trek, cx), asleep);

        // Somebody pressed a key: it stays, and answers.
        connects(&trek, cx);
        pass(cx, 8);
        assert!(!reachable(&trek, cx), "not before it has answered");
        pass(cx, 6);
        assert!(reachable(&trek, cx));
        assert_eq!(note(&trek, cx), None);
    });
}

/// Somebody picked Sleep on one that's plugged in: Windows let Trek run on for minutes once, and
/// paused it at once another time.
#[test]
fn a_machine_asleep_plugged_in_is_reachable_until_it_goes_quiet() {
    run(async |cx| {
        let trek = open(cx);
        let (machine, _) = paired_with(&trek, cx, plugged_in()).await;
        says_it_sleeps(&trek, cx, &machine, plugged_in()).await;
        assert!(reachable(&trek, cx), "it goes on answering");
        assert_eq!(note(&trek, cx), None);
        pass(cx, 9);
        drops(&trek, cx);
        let asleep = note(&trek, cx).expect("it's asleep");
        assert!(asleep.starts_with("Went to sleep at "), "{asleep}");
        assert!(
            asleep.ends_with(". Windows pauses Trek while it sleeps. Press a key on it to go on."),
            "{asleep}"
        );
        // A moment awake is no more back than on battery.
        connects(&trek, cx);
        pass(cx, 6);
        assert!(!reachable(&trek, cx));
        pass(cx, 9);
        assert!(reachable(&trek, cx));
        assert_eq!(note(&trek, cx), None);
    });
}

/// It answered all through: what drops it later is something else.
#[test]
fn a_machine_that_answered_through_its_sleep_isnt_said_to_be_asleep_later() {
    run(async |cx| {
        let trek = open(cx);
        let (machine, _) = paired_with(&trek, cx, plugged_in()).await;
        says_it_sleeps(&trek, cx, &machine, plugged_in()).await;
        for secs in [9, 6, 31, 6] {
            pass(cx, secs);
            assert!(reachable(&trek, cx));
        }
        drops(&trek, cx);
        let quiet = note(&trek, cx).unwrap();
        assert!(quiet.starts_with("Offline since "), "{quiet}");
        assert!(
            quiet.ends_with(
                ". If it's asleep, press a key on it: Windows pauses Trek while it sleeps."
            ),
            "{quiet}"
        );
    });
}

#[test]
fn a_machine_plugged_in_meanwhile_isnt_said_to_be_on_battery() {
    run(async |cx| {
        let trek = open(cx);
        let (machine, says) = paired_with(&trek, cx, on_battery()).await;
        sleeps(&trek, cx, &machine).await;
        *says.lock().unwrap() = plugged_in();
        machine.push(tr::HostEvent::Snapshot(tr::Snapshot {
            full_access: true,
            power: plugged_in(),
            ..Default::default()
        }));
        trek.wait(cx, "its snapshot", |ws| {
            ws.machines.get(M).unwrap().full_access
        })
        .await;
        drops(&trek, cx);
        let asleep = note(&trek, cx).unwrap();
        assert!(asleep.starts_with("Went to sleep at "), "{asleep}");
        assert!(!asleep.contains("battery"), "{asleep}");
    });
}

/// Unplugged and put to sleep at once: no snapshot said so yet.
#[test]
fn a_machine_says_with_it_that_its_on_battery() {
    run(async |cx| {
        let trek = open(cx);
        let (machine, _) = paired_with(&trek, cx, plugged_in()).await;
        sleeps(&trek, cx, &machine).await;
        assert!(note(&trek, cx).unwrap().starts_with("Went to sleep at "));
    });
}

/// It dropped without a word: off, asleep and out of reach look the same.
#[test]
fn a_machine_that_only_went_quiet_isnt_said_to_be_asleep() {
    run(async |cx| {
        let trek = open(cx);
        let (_machine, _) = paired_with(&trek, cx, on_battery()).await;
        drops(&trek, cx);
        let quiet = note(&trek, cx).unwrap();
        assert!(quiet.starts_with("Offline since "), "{quiet}");
        assert!(
            quiet.contains("If it's asleep, press a key on it"),
            "{quiet}"
        );
        connects(&trek, cx);
        assert!(reachable(&trek, cx));
    });
}

/// Older ones say nothing of their sleep. Macs and ordinary PCs say when, and that's all: Trek
/// isn't paused there, so nothing is said of a key to press.
#[test]
fn a_machine_whose_sleep_doesnt_pause_trek_is_as_it_was() {
    run(async |cx| {
        let trek = open(cx);
        let (machine, _) = paired_with(&trek, cx, None).await;
        drops(&trek, cx);
        let offline = note(&trek, cx).unwrap();
        assert!(offline.starts_with("Offline since "), "{offline}");
        assert!(!offline.contains("asleep"), "{offline}");
        connects(&trek, cx);
        assert!(reachable(&trek, cx));

        says_it_sleeps(&trek, cx, &machine, None).await;
        assert!(reachable(&trek, cx), "it answers until it's gone");
        drops(&trek, cx);
        let asleep = note(&trek, cx).unwrap();
        assert!(asleep.starts_with("Went to sleep at "), "{asleep}");
        assert!(!asleep.contains("Windows"), "{asleep}");
        connects(&trek, cx);
        assert!(reachable(&trek, cx), "back at once");
        assert_eq!(note(&trek, cx), None);
    });
}

/// It's passed over as the others are introduced while it isn't known to be awake: once it is, it
/// hears of them again, so it can be asked to wake one.
#[test]
fn one_that_was_paused_can_wake_others_again() {
    run(async |cx| {
        let trek = open(cx);
        let introduced = Arc::new(Mutex::new(0));
        let count = introduced.clone();
        let (link, machine) = scripted_saying(
            "Studio",
            &[tr::feature::MACHINES, tr::feature::WAKE],
            move |req, _| {
                if let tr::HostRequest::WakePeers { reply, .. } = req {
                    *count.lock().unwrap() += 1;
                    let _ = reply.send(Ok(vec!["desktop".into()]));
                }
            },
            |s| s.power = on_battery(),
        );
        pair_scripted(&trek, cx, M, link).await;
        let first = introduced.clone();
        trek.wait(cx, "the others introduced", move |_| {
            *first.lock().unwrap() > 0
        })
        .await;
        sleeps(&trek, cx, &machine).await;
        drops(&trek, cx);
        connects(&trek, cx);
        pass(cx, 1);
        let before = *introduced.lock().unwrap();
        pass(cx, 8);
        pass(cx, 6);
        assert!(reachable(&trek, cx));
        let again = introduced.clone();
        trek.wait(cx, "them introduced again", move |_| {
            *again.lock().unwrap() > before
        })
        .await;
    });
}

/// No packet brings back one that Windows pauses, whatever is known of its adapters.
#[test]
fn one_that_pauses_is_never_offered_wake() {
    run(async |cx| {
        let trek = open(cx);
        let (_machine, _) = paired_with(&trek, cx, on_battery()).await;
        let offered = |trek: &Trek, cx: &mut TestAppContext, power: Option<tr::Power>| {
            trek.update(cx, |ws, _| {
                ws.machines.nets = trek_app::wake::here();
                let m = (ws.machines.list.iter_mut()).find(|m| m.id() == M).unwrap();
                m.entry.power = power;
                m.entry.wake = Some(trek_app::wake::info());
                ws.can_wake(M)
            })
        };
        assert!(!offered(&trek, cx, None), "it answers");
        drops(&trek, cx);
        assert!(!offered(&trek, cx, on_battery()));
        assert!(!offered(&trek, cx, plugged_in()));
        assert!(offered(&trek, cx, None), "ordinary sleep");
        // Nor told what to turn on for it, by what it said before its firmware paused it.
        let advised = |trek: &Trek, cx: &mut TestAppContext, power: Option<tr::Power>| {
            trek.update(cx, |ws, _| {
                let m = (ws.machines.list.iter_mut()).find(|m| m.id() == M).unwrap();
                m.entry.power = power;
                m.entry.wake.as_mut().unwrap().turn_on = Some("Turn it on.".into());
                m.wake_advice().is_some()
            })
        };
        assert!(advised(&trek, cx, None));
        assert!(!advised(&trek, cx, on_battery()));
    });
}

/// The scripted machine M, which a packet can wake, paired here.
async fn paired_wakes(trek: &Trek, cx: &mut TestAppContext) -> tr::RemoteHandle {
    let (machine, way) = paired_wakes_through(trek, cx).await;
    // Dropped, it would end the connection.
    std::mem::forget(way);
    machine
}

async fn paired_wakes_through(
    trek: &Trek,
    cx: &mut TestAppContext,
) -> (tr::RemoteHandle, (String, Way)) {
    let (mut link, machine) = scripted_with(
        "Studio",
        &[tr::feature::MACHINES, tr::feature::WAKE],
        |req, _| match req {
            tr::HostRequest::WakeInfo { reply } => {
                let _ = reply.send(Ok(trek_app::wake::info()));
            }
            tr::HostRequest::WakePeers { reply, .. } => {
                let _ = reply.send(Ok(vec![]));
            }
            _ => {}
        },
    );
    let way = through_a_way(&mut link);
    pair_scripted(trek, cx, M, link).await;
    trek.wait(cx, "how to wake it", |ws| {
        ws.machines.get(M).is_some_and(|m| m.entry.wake.is_some())
    })
    .await;
    trek.update(cx, |ws, _| ws.machines.nets = trek_app::wake::here());
    (machine, way)
}

/// A Mac goes on answering from half-wakes. It's asleep here all the same, from its word
/// that it goes to sleep until its word that it's awake, or until somebody wants it.
#[test]
fn a_machine_that_answers_from_its_sleep_is_asleep_until_it_says_otherwise() {
    run(async |cx| {
        let trek = open(cx);
        let machine = paired_wakes(&trek, cx).await;
        let sleeps = tr::HostEvent::GoingToSleep { power: None };
        machine.push(sleeps.clone());
        trek.wait(cx, "Wake offered", |ws| ws.can_wake(M)).await;
        let asleep = note(&trek, cx).unwrap();
        assert!(asleep.starts_with("Went to sleep at "), "{asleep}");

        // It says more in a half-wake, and this computer's network changes.
        machine.push(tr::HostEvent::Snapshot(tr::Snapshot::default()));
        machine.push(sleeps.clone());
        trek.update(cx, |ws, cx| {
            let here = ws.machines.here.clone();
            ws.machines_network(here, true, cx);
            // Nor does Trek coming to the front: it was heard from just now.
            ws.look_from_the_front(cx);
        });
        for _ in 0..10 {
            std::thread::sleep(Duration::from_millis(100));
            pass(cx, 5);
            assert!(!reachable(&trek, cx));
        }
        assert_eq!(note(&trek, cx), Some(asleep));
        assert!(trek.read(cx, |ws, _| ws.can_wake(M)));

        machine.push(tr::HostEvent::Awake);
        trek.wait(cx, "it back by its own word", |ws| {
            ws.machines.get(M).unwrap().reachable()
        })
        .await;
        assert_eq!(note(&trek, cx), None);

        // Opening a thread of it is asking for it.
        machine.push(sleeps);
        trek.wait(cx, "it asleep again", |ws| ws.can_wake(M)).await;
        trek.update(cx, |ws, cx| {
            ws.navigate(Route::Thread(machines::local_id(M, "t1")), cx)
        });
        trek.wait(cx, "it back", |ws| ws.machines.get(M).unwrap().reachable())
            .await;
    });
}

/// It said it would sleep and then didn't, before it was left alone.
#[test]
fn a_machine_that_takes_its_sleep_back_stays_as_it_was() {
    run(async |cx| {
        let trek = open(cx);
        let machine = paired_wakes(&trek, cx).await;
        machine.push(tr::HostEvent::GoingToSleep { power: None });
        machine.push(tr::HostEvent::Awake);
        machine.push(tr::HostEvent::Snapshot(tr::Snapshot {
            full_access: true,
            ..Default::default()
        }));
        trek.wait(cx, "what it said after that", |ws| {
            ws.machines.get(M).unwrap().full_access
        })
        .await;
        pass(cx, 5);
        std::thread::sleep(Duration::from_millis(200));
        pass(cx, 1);
        assert!(reachable(&trek, cx));
        assert_eq!(note(&trek, cx), None);
    });
}

/// Trek stays in the background, and an agent wants a computer that sleeps.
#[test]
fn an_agent_that_asks_for_a_sleeping_machine_has_it_looked_for() {
    run(async |cx| {
        let trek = open(cx);
        let (machine, way) = paired_wakes_through(&trek, cx).await;
        let caller = trek.quiet_thread(cx);
        machine.push(tr::HostEvent::GoingToSleep { power: None });
        trek.wait(cx, "it asleep", |ws| ws.can_wake(M)).await;
        looked_for_if_something_waits(&trek, cx, M, &way, true, async |cx| {
            let asked = serde_json::json!({ "prompt": "mock:say hi", "machine": "Studio" });
            let refused = agent_call(&trek, cx, &caller, "start_thread", asked).await;
            let why = refused.unwrap_err();
            assert!(why.contains("is offline"), "{why}");
        })
        .await;
        // What other computers there are is no question to this one.
        looked_for_if_something_waits(&trek, cx, M, &way, false, async |cx| {
            let all = serde_json::json!({});
            (agent_call(&trek, cx, &caller, "list_threads", all).await).unwrap();
        })
        .await;
    });
}
