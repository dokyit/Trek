//! What Trek tells the system: alerts (toasts, banners, sounds) and where clicking them leads,
//! the Dock badge, and keeping the Mac awake while agents work. Banners go to the test platform,
//! sounds and the badge to `system`'s test hooks: nothing reaches the real system.

mod common;

use common::{Trek, open_with, run};
use gpui_kit::{SystemNotificationResponse, TestAppContext, VisualTestContext};
use std::cell::RefCell;
use std::rc::Rc;
use trek_agents::{AgentEvent, Decision};
use trek_app::system::{DOCK_BADGE, SOUNDS};
use trek_app::workspace::{Route, WorkspaceEvent};
use trek_core::RunState;
use trek_core::settings::NotifyMode;

/// A Trek window with the app-wide alert handling the app installs at launch.
fn alerting(cx: &mut TestAppContext, mode: NotifyMode) -> Trek {
    let trek = open_with(cx, |s| s.notifications.mode = mode);
    cx.update(|cx| {
        // Banners are only recorded once the app has an identity, as on a real system.
        cx.set_app_identity("dev.trek.Trek", "Trek");
        trek_app::root::init(trek.ws.clone(), cx);
    });
    SOUNDS.with(|n| n.set(0));
    trek
}

/// Attention messages the workspace raises from now on.
fn attention(trek: &Trek, cx: &mut TestAppContext) -> Rc<RefCell<Vec<String>>> {
    let seen = Rc::new(RefCell::new(vec![]));
    let sink = seen.clone();
    cx.update(|cx| {
        cx.subscribe(&trek.ws, move |_, event: &WorkspaceEvent, _| {
            if let WorkspaceEvent::Attention { message, .. } = event {
                sink.borrow_mut().push(message.to_string());
            }
        })
        .detach()
    });
    seen
}

fn titled(trek: &Trek, cx: &mut TestAppContext, title: &str) -> String {
    let id = trek.quiet_thread(cx);
    trek.update(cx, |ws, cx| ws.rename(&id, title.into(), cx));
    id
}

fn finish(trek: &Trek, cx: &mut TestAppContext, id: &str, error: Option<&str>) {
    let events = vec![
        AgentEvent::TextDelta("Done.".into()),
        AgentEvent::TurnComplete {
            error: error.map(Into::into),
        },
    ];
    trek.update(cx, |ws, cx| ws.apply_events(id, events, cx));
}

fn ask(trek: &Trek, cx: &mut TestAppContext, id: &str) {
    let ask = AgentEvent::PermissionRequest {
        request_id: format!("{id}-ask"),
        title: "Run command".into(),
        detail: "make deploy".into(),
        prompt: None,
        call: None,
    };
    trek.update(cx, |ws, cx| {
        ws.apply_events(
            id,
            vec![AgentEvent::TextDelta("Deploying.".into()), ask],
            cx,
        )
    });
}

fn banners(cx: &TestAppContext) -> Vec<(String, String)> {
    cx.shown_system_notifications()
        .into_iter()
        .map(|n| (n.tag.to_string(), n.title.to_string()))
        .collect()
}

fn toasts(trek: &Trek, cx: &mut TestAppContext) -> usize {
    trek.window(cx, |window, cx| trek_app::toast::count(window, cx))
}

/// Let the toast's entrance (real time, 400 ms) finish.
fn settled_in(trek: &Trek, cx: &mut TestAppContext) {
    std::thread::sleep(std::time::Duration::from_millis(450));
    trek.render(cx);
}

fn sounds() -> usize {
    SOUNDS.with(|n| n.get())
}

fn focus(trek: &Trek, cx: &mut TestAppContext) {
    trek.window(cx, |window, _| window.activate_window());
    cx.run_until_parked();
}

/// Another app comes to the front.
fn blur(trek: &Trek, cx: &mut TestAppContext) {
    VisualTestContext::from_window(trek.window, cx).deactivate_window();
}

#[test]
fn alerts_follow_focus_and_what_is_on_screen() {
    run(async |cx| {
        let trek = alerting(cx, NotifyMode::BannerAndSound);
        let said = attention(&trek, cx);
        let away = titled(&trek, cx, "Fix the login bug");
        let here = titled(&trek, cx, "Write the docs");
        focus(&trek, cx);

        // Looking at it in the focused window: nothing at all.
        finish(&trek, cx, &here, None);
        assert_eq!(*said.borrow(), ["Finished: Write the docs"]);
        assert_eq!((toasts(&trek, cx), banners(cx).len(), sounds()), (0, 0, 0));

        // Another thread while Trek is in front: a toast only (banners wait for the background).
        finish(&trek, cx, &away, None);
        assert_eq!(
            said.borrow().last().map(String::as_str),
            Some("Finished: Fix the login bug")
        );
        assert_eq!((toasts(&trek, cx), banners(cx).len(), sounds()), (1, 0, 0));
        // Clicking the toast opens that thread (once it has slid into place: mid-slide, the
        // press and the release land on different frames and make no click).
        settled_in(&trek, cx);
        trek.click(cx, "notification");
        assert_eq!(
            trek.read(cx, |ws, _| ws.route.clone()),
            Route::Thread(away.clone())
        );

        // In the background: a banner and the sound, even for the thread on screen.
        blur(&trek, cx);
        ask(&trek, cx, &away);
        assert_eq!(
            said.borrow().last().map(String::as_str),
            Some("Waiting: run make deploy? · Fix the login bug")
        );
        assert_eq!(
            banners(cx),
            [(
                format!("trek-attention-{away}"),
                "Waiting: run make deploy? · Fix the login bug".to_string()
            )]
        );
        assert_eq!(sounds(), 1);

        // A failed turn says so; a turn the user stopped says nothing.
        finish(&trek, cx, &here, Some("The agent crashed"));
        assert_eq!(
            said.borrow().last().map(String::as_str),
            Some("Failed: Write the docs")
        );
        assert_eq!(
            banners(cx).last(),
            Some(&(
                format!("trek-attention-{here}"),
                "Failed: Write the docs".to_string()
            ))
        );
        let before = said.borrow().len();
        trek.update(cx, |ws, cx| {
            ws.apply_events(
                &away,
                vec![AgentEvent::TurnComplete {
                    error: Some("Interrupted".into()),
                }],
                cx,
            )
        });
        assert_eq!(said.borrow().len(), before, "no alert for a stop");

        // Clicking a banner brings Trek forward on its thread.
        cx.simulate_system_notification_response(SystemNotificationResponse {
            tag: format!("trek-attention-{here}").into(),
            action_id: None,
        });
        cx.run_until_parked();
        assert_eq!(
            trek.read(cx, |ws, _| ws.route.clone()),
            Route::Thread(here.clone())
        );
        assert_eq!(
            cx.update(|cx| cx.active_window()),
            trek.read(cx, |ws, _| ws.main_window),
            "the main window came forward"
        );
        assert_eq!(
            cx.update(|cx| cx.windows().len()),
            1,
            "no second main window"
        );
        // Tags Trek didn't post are left alone.
        cx.simulate_system_notification_response(SystemNotificationResponse {
            tag: "something-else".into(),
            action_id: None,
        });
        cx.run_until_parked();
        assert_eq!(
            trek.read(cx, |ws, _| ws.route.clone()),
            Route::Thread(here.clone())
        );
    });
}

#[test]
fn banners_open_threads_in_their_own_window_or_a_reopened_main_window() {
    run(async |cx| {
        let trek = alerting(cx, NotifyMode::Banner);
        let popped = titled(&trek, cx, "Popped out");
        let other = titled(&trek, cx, "Stays in main");
        let own = trek.open_thread_window(cx, &popped);
        blur(&trek, cx);
        VisualTestContext::from_window(own, cx).deactivate_window();
        finish(&trek, cx, &popped, None);
        assert_eq!(sounds(), 0, "banner only");
        cx.simulate_system_notification_response(SystemNotificationResponse {
            tag: format!("trek-attention-{popped}").into(),
            action_id: None,
        });
        cx.run_until_parked();
        assert_eq!(
            cx.update(|cx| cx.active_window()),
            Some(own),
            "its own window comes forward"
        );
        assert_eq!(
            trek.read(cx, |ws, _| ws.route.clone()),
            Route::Thread(other.clone()),
            "the main window is left as it was"
        );

        // With the main window closed, a banner still goes out, and clicking it reopens the
        // main window on the thread.
        trek.window(cx, |window, _| window.remove_window());
        cx.run_until_parked();
        VisualTestContext::from_window(own, cx).deactivate_window();
        finish(&trek, cx, &other, Some("Out of credits"));
        assert_eq!(
            banners(cx).last().map(|(_, t)| t.as_str()),
            Some("Failed: Stays in main")
        );
        cx.simulate_system_notification_response(SystemNotificationResponse {
            tag: format!("trek-attention-{other}").into(),
            action_id: None,
        });
        cx.run_until_parked();
        let main = trek
            .read(cx, |ws, _| ws.main_window)
            .expect("the main window is back");
        assert_ne!(main, trek.window, "a new main window");
        assert_eq!(
            trek.read(cx, |ws, _| ws.route.clone()),
            Route::Thread(other.clone())
        );
    });
}

#[test]
fn alerts_off_still_toast_threads_off_screen() {
    run(async |cx| {
        let trek = alerting(cx, NotifyMode::Off);
        let away = titled(&trek, cx, "Background job");
        titled(&trek, cx, "On screen");
        blur(&trek, cx);
        finish(&trek, cx, &away, None);
        assert_eq!((toasts(&trek, cx), banners(cx).len(), sounds()), (1, 0, 0));
    });
}

fn badge() -> usize {
    DOCK_BADGE.with(|b| b.get())
}

#[test]
fn the_dock_badge_counts_threads_waiting_on_the_user() {
    run(async |cx| {
        let trek = open_with(cx, |s| s.notifications.dock_badge = true);
        DOCK_BADGE.with(|b| b.set(0));
        cx.update(|cx| trek_app::system::init(trek.ws.clone(), cx));
        let asking = trek.quiet_thread(cx);
        let failing = trek.quiet_thread(cx);
        let finished = trek.quiet_thread(cx);
        assert_eq!(badge(), 0);
        ask(&trek, cx, &asking);
        assert_eq!(badge(), 1);
        finish(&trek, cx, &failing, Some("boom"));
        assert_eq!(badge(), 2);
        // A turn that finished, read or not, doesn't call for the user.
        finish(&trek, cx, &finished, None);
        assert_eq!(badge(), 2);
        trek.update(cx, |ws, cx| ws.mark_unread(&finished, cx));
        assert_eq!(badge(), 2);

        // Answering clears it; so does settling a failure (it's been seen to). Undone, the
        // failure is back.
        trek.update(cx, |ws, cx| {
            ws.respond(&asking, &format!("{asking}-ask"), Decision::Allow, cx)
        });
        assert_eq!(badge(), 1);
        trek.update(cx, |ws, cx| ws.settle(&failing, cx));
        assert_eq!(badge(), 0);
        trek.update(cx, |ws, cx| {
            ws.undo(
                trek_app::workspace::UndoAction::Unsettle(failing.clone()),
                cx,
            )
        });
        assert_eq!(badge(), 1);
        assert_eq!(trek.run_state(cx, &failing), RunState::Failed);
        trek.update(cx, |ws, cx| ws.settle(&failing, cx));
        assert_eq!(badge(), 0);

        // A settled thread that asks again is back in the inbox, and on the badge.
        ask(&trek, cx, &failing);
        assert_eq!(badge(), 1);
        // Archived ones aren't.
        trek.update(cx, |ws, cx| ws.archive(&failing, cx));
        assert_eq!(badge(), 0);

        // The setting hides and shows it.
        ask(&trek, cx, &finished);
        assert_eq!(badge(), 1);
        trek.update(cx, |ws, cx| {
            ws.settings.notifications.dock_badge = false;
            cx.notify();
        });
        assert_eq!(badge(), 0);
        trek.update(cx, |ws, cx| {
            ws.settings.notifications.dock_badge = true;
            cx.notify();
        });
        assert_eq!(badge(), 1);
    });
}

#[test]
fn the_taskbar_badge_follows_the_main_window_where_the_button_is_the_windows() {
    use trek_app::system::BADGE_ON;
    run(async |cx| {
        let trek = open_with(cx, |s| s.notifications.dock_badge = true);
        // The app-wide handling `main` installs: the main window's closing and reopening.
        cx.update(|cx| {
            trek_app::root::init(trek.ws.clone(), cx);
            trek_app::system::init(trek.ws.clone(), cx);
        });
        let first = trek
            .read(cx, |ws, _| ws.main_window)
            .expect("a main window");
        let asking = trek.quiet_thread(cx);
        // Another thread on screen: the one asking is waiting off to the side.
        trek.quiet_thread(cx);
        ask(&trek, cx, &asking);
        assert_eq!((badge(), BADGE_ON.with(|w| w.get())), (1, Some(first)));

        // Close the main window and open another: a taskbar button belongs to its window, so the
        // new one gets the badge; the Dock tile is the app's, and nothing is asked again.
        trek.window(cx, |window, _| window.remove_window());
        cx.run_until_parked();
        cx.update(|cx| trek_app::root::show_main(trek.ws.clone(), cx));
        cx.run_until_parked();
        let second = trek
            .read(cx, |ws, _| ws.main_window)
            .expect("a new main window");
        assert_ne!(first, second);
        assert_eq!(
            BADGE_ON.with(|w| w.get()),
            Some(if cfg!(windows) { second } else { first })
        );
        assert_eq!(badge(), 1);

        // Answered: cleared, on the window it's on.
        trek.update(cx, |ws, cx| {
            ws.respond(&asking, &format!("{asking}-ask"), Decision::Allow, cx)
        });
        assert_eq!((badge(), BADGE_ON.with(|w| w.get())), (0, Some(second)));
    });
}

#[test]
fn a_banner_is_the_message_alone_and_clicking_it_needs_no_button() {
    run(async |cx| {
        let trek = alerting(cx, NotifyMode::Banner);
        let id = titled(&trek, cx, "Fix the login bug");
        blur(&trek, cx);
        finish(&trek, cx, &id, None);
        let shown = cx.shown_system_notifications();
        let [banner] = shown.as_slice() else {
            panic!("one banner, got {}", shown.len())
        };
        // What Windows (and macOS) show: the title, and nothing to press but the banner itself.
        assert_eq!(banner.title.as_ref(), "Finished: Fix the login bug");
        assert!(banner.body.is_empty() && banner.actions.is_empty());
        // Windows reports a click on the toast body with no action.
        cx.simulate_system_notification_response(SystemNotificationResponse {
            tag: banner.tag.clone(),
            action_id: None,
        });
        cx.run_until_parked();
        assert_eq!(trek.read(cx, |ws, _| ws.route.clone()), Route::Thread(id));
    });
}

/// A Windows banner carries its thread's `trek://` link, which Windows opens when it's clicked:
/// that starts Trek after it has quit, where the click on its own reaches no one. Only from the
/// Trek the links open (a trial build's would open the user's own Trek); a Mac's goes as it did.
#[test]
fn a_banner_opens_its_thread_s_link_only_from_the_trek_the_links_open() {
    run(async |cx| {
        let trek = alerting(cx, NotifyMode::Banner);
        let id = titled(&trek, cx, "Fix the login bug");
        let tag = format!("trek-attention-{id}");
        blur(&trek, cx);
        trek_app::winsys::set_owns_links(false);
        finish(&trek, cx, &id, None);
        assert_eq!(banners(cx).len(), 1);
        assert_eq!(
            cx.system_notification_launch(&tag),
            None,
            "not this Trek's links"
        );

        trek_app::winsys::set_owns_links(true);
        ask(&trek, cx, &id);
        assert_eq!(banners(cx).len(), 2);
        let link = cx.system_notification_launch(&tag).map(|l| l.to_string());
        trek_app::winsys::set_owns_links(false);
        if cfg!(windows) {
            assert_eq!(link, Some(format!("trek://thread/{id}")));
        } else {
            assert_eq!(link, None);
        }
    });
}

/// What the link does when Windows launches Trek on it: a Trek that had quit opens on the thread,
/// and a running one is handed the link and shows the thread as a click on the banner would, in
/// its own window when it has one.
#[test]
fn a_banner_s_link_reveals_its_thread_at_launch_and_when_handed_over() {
    use trek_app::single_instance::Forwarded;
    use trek_ipc::instance::Open;
    run(async |cx| {
        let trek = alerting(cx, NotifyMode::Banner);
        let quiet = titled(&trek, cx, "Quiet");
        let finished = titled(&trek, cx, "Finished one");
        let popped = titled(&trek, cx, "Popped out");
        trek.update(cx, |ws, cx| ws.navigate(Route::Thread(quiet.clone()), cx));
        let (links, heard) = async_channel::unbounded();
        let (tx, rx) = async_channel::unbounded();
        let ws = trek.ws.clone();
        // Started by the click: the link is the launch's own, opened once the window is up.
        cx.update(|cx| {
            trek_app::single_instance::hear(
                Some(rx),
                vec![format!("trek://thread/{finished}")],
                ws,
                links,
                cx,
            )
        });
        trek.update(cx, |ws, cx| ws.hear_deep_links(heard, cx));
        cx.run_until_parked();
        assert_eq!(
            trek.read(cx, |ws, _| ws.route.clone()),
            Route::Thread(finished.clone())
        );

        // Running, with the thread in a window of its own: that window comes forward.
        let own = trek.open_thread_window(cx, &popped);
        blur(&trek, cx);
        VisualTestContext::from_window(own, cx).deactivate_window();
        let (done, answer) = async_channel::bounded(1);
        tx.try_send(Forwarded {
            open: Open {
                args: vec![format!("trek://thread/{popped}")],
                background: false,
            },
            done,
        })
        .unwrap();
        cx.run_until_parked();
        assert_eq!(answer.try_recv(), Ok(Ok(())));
        assert_eq!(cx.update(|cx| cx.active_window()), Some(own));
        assert_eq!(
            trek.read(cx, |ws, _| ws.route.clone()),
            Route::Thread(finished.clone()),
            "the main window is left as it was"
        );
    });
}

#[test]
fn the_mac_stays_awake_exactly_while_agents_work() {
    run(async |cx| {
        let trek = open_with(cx, |s| s.general.prevent_sleep_while_running = true);
        cx.update(|cx| trek_app::system::init(trek.ws.clone(), cx));
        assert_eq!(cx.active_idle_sleep_preventions(), 0);

        // Working through the checks below: a loaded runner can take seconds to reach them.
        let id = trek.send(cx, "mock:long 8s");
        let tid = id.clone();
        trek.wait(cx, "the build to start", |ws| {
            ws.any_turn_running()
                && ws.live[&tid]
                    .items
                    .iter()
                    .any(|i| matches!(i, trek_core::store::Item::Tool { .. }))
        })
        .await;
        assert_eq!(
            cx.active_idle_sleep_preventions(),
            1,
            "held while the turn runs"
        );
        // A second running turn shares it.
        let other = trek.update(cx, |ws, cx| {
            ws.navigate(
                Route::Draft {
                    project: Some(trek.project.clone()),
                },
                cx,
            );
            ws.route.clone()
        });
        assert!(matches!(other, Route::Draft { .. }));
        let second = trek.send(cx, "mock:long 5s");
        let sid = second.clone();
        trek.wait(cx, "the second build", |ws| {
            ws.live.get(&sid).is_some_and(|l| l.turn_started.is_some())
        })
        .await;
        assert_eq!(cx.active_idle_sleep_preventions(), 1);

        // Turned off mid-turn: let go at once; back on: held again.
        trek.update(cx, |ws, cx| {
            ws.settings.general.prevent_sleep_while_running = false;
            cx.notify();
        });
        assert_eq!(cx.active_idle_sleep_preventions(), 0);
        trek.update(cx, |ws, cx| {
            ws.settings.general.prevent_sleep_while_running = true;
            cx.notify();
        });
        assert_eq!(cx.active_idle_sleep_preventions(), 1);

        trek.wait_done(cx, &second, RunState::Idle).await;
        trek.wait_done(cx, &id, RunState::Idle).await;
        assert_eq!(
            cx.active_idle_sleep_preventions(),
            0,
            "released when every turn is over"
        );

        // Waiting on the user isn't working: the Mac may sleep.
        let asking = trek.send(cx, "needs permission");
        trek.wait_needs_you(cx, &asking).await;
        assert_eq!(cx.active_idle_sleep_preventions(), 0);
        let rid = trek.request(cx, &asking);
        trek.update(cx, |ws, cx| ws.respond(&asking, &rid, Decision::Allow, cx));
        assert_eq!(cx.active_idle_sleep_preventions(), 1, "working again");
        trek.wait_done(cx, &asking, RunState::Idle).await;
        assert_eq!(cx.active_idle_sleep_preventions(), 0);
    });
}

/// "Stay reachable while plugged in": held for exactly as long as it's on, devices can connect and
/// the computer is plugged in, beside what the agents' work holds.
#[test]
fn a_plugged_in_computer_stays_reachable_when_asked_to() {
    use trek_app::power::Power;
    run(async |cx| {
        let trek = open_with(cx, |s| s.general.prevent_sleep_while_running = true);
        cx.update(|cx| trek_app::system::init(trek.ws.clone(), cx));
        let held = |cx: &mut gpui_kit::TestAppContext| {
            cx.run_until_parked();
            cx.active_idle_sleep_preventions()
        };
        let power = |cx: &mut gpui_kit::TestAppContext, plugged_in, pauses| {
            let now = Power { plugged_in, pauses };
            trek.update(cx, |ws, cx| ws.power_is(now, cx));
        };
        let wanted = |cx: &mut gpui_kit::TestAppContext, on| {
            trek.update(cx, |ws, cx| {
                ws.settings.mobile.stay_reachable = on;
                cx.notify();
            })
        };
        trek.update(cx, |ws, _| ws.start_test_remote());
        power(cx, true, false);
        assert_eq!(held(cx), 0, "off unless somebody turns it on");
        wanted(cx, true);
        assert_eq!(held(cx), 1);
        power(cx, false, false);
        assert_eq!(held(cx), 0, "nothing on battery");
        power(cx, true, false);
        assert_eq!(held(cx), 1, "plugged in again");

        // What's held is left alone, on a computer whose sleep pauses Trek too: a sleep somebody
        // picks is theirs. It's asked for anew once that's over, never twice over.
        cx.set_idle_sleep_prevention_fails(true);
        power(cx, true, true);
        power(cx, true, true);
        assert_eq!(held(cx), 1);
        trek.update(cx, |ws, cx| {
            ws.system_sleeps();
            ws.system_wakes(cx);
        });
        assert_eq!(held(cx), 0, "asked anew, and it wouldn't");
        cx.set_idle_sleep_prevention_fails(false);
        trek.update(cx, |ws, cx| ws.system_wakes(cx));
        assert_eq!(held(cx), 1);
        trek.update(cx, |ws, cx| ws.system_wakes(cx));
        assert_eq!(held(cx), 1);

        // A system that won't isn't taken to hold it. Settings says so, and it's asked again.
        let refused = |cx: &gpui_kit::TestAppContext| trek.read(cx, |ws, _| ws.stay_refused);
        wanted(cx, false);
        cx.set_idle_sleep_prevention_fails(true);
        wanted(cx, true);
        assert_eq!(held(cx), 0);
        assert!(refused(cx).is_some());
        cx.set_idle_sleep_prevention_fails(false);
        power(cx, true, false);
        assert_eq!(held(cx), 0, "not at every look");
        trek.update(cx, |ws, cx| {
            let long_ago = ws
                .stay_refused
                .and_then(|at| at.checked_sub(std::time::Duration::from_secs(5 * 60)));
            ws.stay_refused = long_ago;
            let now = Power {
                plugged_in: true,
                pauses: false,
            };
            ws.power_is(now, cx);
            assert!(ws.stay_refused > long_ago, "not again before it answers");
        });
        assert_eq!(held(cx), 1);
        assert!(refused(cx).is_none());

        // The agents' own is another: neither lets go of the other's.
        let id = trek.send(cx, "needs permission");
        trek.wait_needs_you(cx, &id).await;
        let rid = trek.request(cx, &id);
        trek.update(cx, |ws, cx| ws.respond(&id, &rid, Decision::Allow, cx));
        assert_eq!(held(cx), 2);
        wanted(cx, false);
        assert_eq!(held(cx), 1, "the agent still works");
        wanted(cx, true);
        trek.wait_done(cx, &id, RunState::Idle).await;
        assert_eq!(held(cx), 1, "and this stays when it's done");

        trek.update(cx, |ws, cx| {
            ws.remote = None;
            cx.notify();
        });
        assert_eq!(held(cx), 0, "no device can connect");
    });
}

/// A command an agent left running, after its turn: a build keeps the computer awake until it has
/// ended, was stopped, lost its agent or ran past the limit; a server never does.
#[test]
fn a_build_left_running_keeps_the_mac_awake_and_a_server_doesnt() {
    use std::time::{Duration, Instant};
    use trek_agents::{AgentEvent, BackgroundKind, BackgroundTask};
    use trek_app::workspace::{AWAKE_FOR_A_GUESS, AWAKE_FOR_A_JOB};
    run(async |cx| {
        let trek = open_with(cx, |s| s.general.prevent_sleep_while_running = true);
        cx.update(|cx| trek_app::system::init(trek.ws.clone(), cx));
        let id = trek.send(cx, "hello");
        trek.wait_done(cx, &id, RunState::Idle).await;
        let held = |cx: &gpui_kit::TestAppContext| cx.active_idle_sleep_preventions();
        assert_eq!(held(cx), 0);
        // What Claude Code reports: the agent's words for it, and the call that has the command.
        let leaves = |cx: &mut gpui_kit::TestAppContext, commands: &[&str]| {
            let mut events = vec![];
            for command in commands {
                events.push(AgentEvent::ToolStarted {
                    id: format!("call {command}"),
                    title: "Run command".into(),
                    detail: command.to_string(),
                });
                events.push(AgentEvent::ToolFinished {
                    id: format!("call {command}"),
                    output: "Command running in background".into(),
                    ok: true,
                });
            }
            let tasks = commands.iter().map(|command| BackgroundTask {
                id: command.to_string(),
                kind: BackgroundKind::Shell,
                title: "Something for later".into(),
                call: Some(format!("call {command}")),
                readable: false,
                stoppable: true,
            });
            events.push(AgentEvent::Background(tasks.collect()));
            // The calls were a turn of the agent's own, and it's over.
            events.push(AgentEvent::TurnComplete { error: None });
            trek.update(cx, |ws, cx| ws.apply_events(&id, events, cx));
            cx.run_until_parked();
        };
        // `false`: this computer hasn't been up that long, so there's no such moment (Windows).
        let began = |cx: &mut gpui_kit::TestAppContext, ago: Duration| {
            if Instant::now().checked_sub(ago).is_none() {
                return false;
            }
            trek.update(cx, |ws, cx| {
                for b in &mut ws.live.get_mut(&id).unwrap().background {
                    b.started = Instant::now().checked_sub(ago).unwrap();
                }
                cx.notify();
            });
            cx.run_until_parked();
            true
        };

        leaves(cx, &["npm run dev"]);
        assert_eq!(held(cx), 0, "a server runs for good");
        leaves(cx, &["npm run dev", "cargo build --release"]);
        assert_eq!(held(cx), 1, "a build beside it");
        assert!(
            !trek.read(cx, |ws, _| ws.any_turn_running()),
            "it's no turn"
        );
        leaves(cx, &["npm run dev"]);
        assert_eq!(held(cx), 0, "the build ended");

        // Off: never. On again: held again.
        leaves(cx, &["cargo test"]);
        for (on, holds) in [(false, 0), (true, 1)] {
            trek.update(cx, |ws, cx| {
                ws.settings.general.prevent_sleep_while_running = on;
                cx.notify();
            });
            assert_eq!(held(cx), holds);
        }

        // Up to the limit, which passes with nothing else going on in Trek. One that can't be told
        // has a shorter one.
        let minute = Duration::from_secs(60);
        if began(cx, AWAKE_FOR_A_JOB - minute) {
            assert_eq!(held(cx), 1);
        }
        if began(cx, AWAKE_FOR_A_JOB + minute) {
            assert_eq!(held(cx), 0, "it hangs");
        }
        leaves(cx, &["./deploy.sh"]);
        assert_eq!(held(cx), 1);
        let left = Duration::from_secs(2);
        if began(cx, AWAKE_FOR_A_GUESS - left) {
            assert_eq!(held(cx), 1);
            std::thread::sleep(left);
            cx.executor().advance_clock(left);
            cx.run_until_parked();
            assert_eq!(held(cx), 0, "nothing had to happen for it to let go");
        }

        // It says where it's served: a server after all, let go with nothing else going on.
        leaves(cx, &["./start.sh"]);
        assert_eq!(held(cx), 1);
        let says = |cx: &mut TestAppContext, output: &str| {
            let said = AgentEvent::TaskOutput {
                id: "./start.sh".into(),
                output: output.into(),
            };
            trek.update(cx, |ws, cx| ws.apply_events(&id, vec![said], cx));
            cx.run_until_parked();
        };
        says(cx, "ready on http://localhost:4000/");
        assert_eq!(held(cx), 0);
        // Nor once that has gone out of the end of its output, whatever has it looked at again.
        says(cx, "GET / 200");
        trek.update(cx, |_, cx| cx.notify());
        cx.run_until_parked();
        assert_eq!(held(cx), 0);

        // Stopped by the user.
        leaves(cx, &["cargo build"]);
        assert_eq!(held(cx), 1);
        trek.update(cx, |ws, cx| ws.stop_background(&id, "cargo build", cx));
        cx.run_until_parked();
        assert_eq!(held(cx), 0);
        // Its agent's process is gone.
        leaves(cx, &["cargo clippy"]);
        assert_eq!(held(cx), 1);
        trek.update(cx, |ws, cx| {
            ws.apply_events(&id, vec![AgentEvent::Exited], cx)
        });
        cx.run_until_parked();
        assert_eq!(held(cx), 0);
    });
}

#[test]
fn the_dock_shows_the_app_icon_picked_in_appearance() {
    use trek_app::system::APP_ICON;
    use trek_app::workspace::SettingsPage;
    use trek_core::settings::AppIcon;
    run(async |cx| {
        let trek = open_with(cx, |_| {});
        APP_ICON.with(|i| i.set(None));
        cx.update(|cx| trek_app::system::init(trek.ws.clone(), cx));
        // The default (Night) goes up at launch, whatever the bundle's icon is.
        assert_eq!(APP_ICON.with(|i| i.get()), Some(AppIcon::Night));
        trek.update(cx, |ws, cx| {
            ws.navigate(Route::Settings(SettingsPage::Appearance), cx)
        });
        trek.render(cx);
        // The app icons are under the theme gallery: scrolled to, as a user would.
        let page = trek.bounds(cx, "settings-content").expect("the page");
        let wheel = gpui_kit::ScrollWheelEvent {
            position: page.center(),
            delta: gpui_kit::ScrollDelta::Pixels(gpui_kit::point(
                gpui_kit::px(0.),
                gpui_kit::px(-600.),
            )),
            ..Default::default()
        };
        trek.window(cx, |window, cx| {
            _ = window.dispatch_event(gpui_kit::InputEvent::to_platform_input(wheel), cx)
        });
        trek.render(cx);
        trek.click(cx, "app-icon-Paper");
        cx.run_until_parked();
        assert_eq!(
            trek.read(cx, |ws, _| ws.settings.appearance.app_icon),
            AppIcon::Paper
        );
        assert_eq!(APP_ICON.with(|i| i.get()), Some(AppIcon::Paper));
        trek.click(cx, "app-icon-Glass");
        cx.run_until_parked();
        assert_eq!(APP_ICON.with(|i| i.get()), Some(AppIcon::Glass));
        trek.click(cx, "app-icon-Night");
        cx.run_until_parked();
        assert_eq!(APP_ICON.with(|i| i.get()), Some(AppIcon::Night));
    });
}
