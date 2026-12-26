//! A machine that Windows pauses while it sleeps on battery (`docs/MULTI-MACHINE.md`, "Asleep, or
//! paused"): it says so beforehand, and a few seconds awake in the middle don't count as back.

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

fn note(trek: &Trek, cx: &TestAppContext) -> Option<String> {
    trek.read(cx, |ws, _| {
        let m = ws.machines.get(M).unwrap();
        machines::offline_note(m, &ws.machines.here, "this Mac")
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

#[test]
fn a_machine_plugged_in_meanwhile_is_back_at_once() {
    run(async |cx| {
        let trek = open(cx);
        let (machine, says) = paired_with(&trek, cx, on_battery()).await;
        sleeps(&trek, cx, &machine).await;
        let plugged_in = tr::Power {
            pauses: true,
            on_battery: false,
        };
        *says.lock().unwrap() = Some(plugged_in);
        let snapshot = tr::Snapshot {
            power: Some(plugged_in),
            ..Default::default()
        };
        machine.push(tr::HostEvent::Snapshot(snapshot));
        trek.wait(cx, "it to be reachable", |ws| {
            ws.machines.get(M).unwrap().reachable()
        })
        .await;
        // Its sleep doesn't pause it then.
        says_it_sleeps(&trek, cx, &machine, Some(plugged_in)).await;
        assert!(reachable(&trek, cx));
    });
}

/// Unplugged and put to sleep at once: no snapshot said so yet.
#[test]
fn a_machine_says_with_it_that_its_on_battery() {
    run(async |cx| {
        let trek = open(cx);
        let plugged_in = tr::Power {
            pauses: true,
            on_battery: false,
        };
        let (machine, _) = paired_with(&trek, cx, Some(plugged_in)).await;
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

/// Older ones, Macs and ordinary PCs say nothing of their sleep.
#[test]
fn a_machine_that_says_nothing_of_its_sleep_is_as_it_was() {
    run(async |cx| {
        let trek = open(cx);
        let (machine, _) = paired_with(&trek, cx, None).await;
        says_it_sleeps(&trek, cx, &machine, None).await;
        assert!(reachable(&trek, cx));
        drops(&trek, cx);
        let offline = note(&trek, cx).unwrap();
        assert!(offline.starts_with("Offline since "), "{offline}");
        assert!(!offline.contains("asleep"), "{offline}");
        connects(&trek, cx);
        assert!(reachable(&trek, cx));
    });
}
