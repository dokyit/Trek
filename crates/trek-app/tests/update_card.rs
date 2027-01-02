//! The update card over the main window (`update_card`), the painting that covers it for a restart
//! and comes off the new version (`cover`), and the sidebar's row once Trek has been updated.

mod common;

use common::{INSTALL_BLOCKED, Trek, open, open_with, run, toasts};
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{TestAppContext, point, px, size};
use std::time::Duration;
use trek_app::cover::{Covered, Making};
use trek_app::updater::card::{Failure, Picture};
use trek_app::workspace::{Route, SettingsPage, UpdateAction, UpdateStatus};
use trek_core::RunState;
use trek_core::settings::Updated;
use trek_core::store::now_ms;
use trek_core::update::{Artifact, AvailableUpdate, Blocker};

const NEXT: &str = "99.0.0";
const NOTES: &str = "## New\n\n- **Draw on a board.** Change it by asking.\n- **Quote a line.**\n";

fn offer(trek: &Trek, cx: &mut TestAppContext, status: UpdateStatus) {
    trek.update(cx, |ws, cx| {
        ws.blocked = Some(None);
        ws.updater.offer = Some(AvailableUpdate {
            version: NEXT.parse().unwrap(),
            built: None,
            notes: NOTES.into(),
            pub_date: String::new(),
            artifact: Artifact {
                url: String::new(),
                sha256: String::new(),
                signature: String::new(),
            },
        });
        ws.updater.status = status;
        cx.notify();
    });
    trek.render(cx);
}

fn found() -> UpdateStatus {
    UpdateStatus::Available {
        version: NEXT.into(),
    }
}

fn getting(progress: f32) -> UpdateStatus {
    UpdateStatus::Downloading {
        version: NEXT.into(),
        progress,
    }
}

fn ready() -> UpdateStatus {
    UpdateStatus::Ready {
        version: NEXT.into(),
        staged: std::env::temp_dir().join("no-such-update/Trek.app"),
    }
}

fn open_card(trek: &Trek, cx: &mut TestAppContext) {
    trek.click(cx, "updater");
    trek.render(cx);
    // With motion on, it fades in.
    frame(trek, cx, 300);
    assert!(trek.visible(cx, "update-card"), "the row opens the card");
}

fn picture(trek: &Trek, cx: &TestAppContext) -> Picture {
    trek.read(cx, |ws, cx| ws.update_card(false, cx).picture)
}

fn moving(cx: &mut TestAppContext) {
    cx.update(|cx| cx.set_reduce_motion(false));
}

fn frame(trek: &Trek, cx: &mut TestAppContext, ms: u64) {
    cx.executor().advance_clock(Duration::from_millis(ms));
    trek.render(cx);
}

/// The row opens the card in each state the updater has one for, and everything that takes a card
/// away takes this one away, leaving the update as it was and the keyboard where it was.
#[test]
fn the_row_opens_it_in_every_state_and_it_goes_away_every_way() {
    run(async |cx| {
        let trek = open(cx);
        for status in [found(), getting(0.4), getting(1.), ready()] {
            offer(&trek, cx, status.clone());
            for way in ["escape", "cross", "beside", "close"] {
                open_card(&trek, cx);
                match way {
                    "escape" => trek.press(cx, "escape"),
                    "cross" => trek.click(cx, "updater-cross"),
                    "beside" => {
                        trek.window(cx, |window, cx| {
                            window.click_at("update-overlay", point(px(8.), px(400.)), cx)
                        });
                        cx.run_until_parked();
                    }
                    _ if trek.visible(cx, "updater-close") => trek.click(cx, "updater-close"),
                    _ => trek.press(cx, "escape"),
                }
                trek.render(cx);
                assert!(!trek.visible(cx, "update-card"), "{way}, {status:?}");
                assert!(!trek.read(cx, |ws, _| ws.overlay_open || ws.update_card_open));
                assert_eq!(trek.read(cx, |ws, _| ws.updater.status.clone()), status);
            }
        }
        trek.type_text(cx, "typed after");
        assert_eq!(trek.composer_text(cx), "typed after");
    });
}

/// The picture is the download's own number and nothing else; the words say the same.
#[test]
fn the_picture_is_as_far_as_the_download() {
    run(async |cx| {
        let trek = open(cx);
        offer(&trek, cx, found());
        assert_eq!(picture(&trek, cx), Picture::Dim);
        for p in [0., 0.37, 0.999] {
            offer(&trek, cx, getting(p));
            assert_eq!(picture(&trek, cx), Picture::To(p));
        }
        let said = trek.read(cx, |ws, cx| ws.update_card(false, cx).head);
        assert!(said.contains("99"), "{said}");
        assert!(!said.contains("100"), "{said}");
        offer(&trek, cx, getting(1.));
        assert_eq!(picture(&trek, cx), Picture::Whole);
        // One that stopped keeps what it had.
        trek.update(cx, |ws, _| {
            ws.updater.failure = Failure::Download(0.37);
            ws.updater.status = UpdateStatus::Failed(trek_i18n::said!(
                "updater-check-failed",
                error = "no connection"
            ));
        });
        assert_eq!(picture(&trek, cx), Picture::To(0.37));
    });
}

/// Skipping is for a download the user starts by hand: the row goes until something newer comes,
/// and Settings still offers it.
#[test]
fn a_version_is_skipped_only_when_downloads_wait_for_the_user() {
    run(async |cx| {
        let trek = open(cx);
        offer(&trek, cx, found());
        open_card(&trek, cx);
        assert!(!trek.visible(cx, "updater-skip"));
        trek.press(cx, "escape");

        trek.update(cx, |ws, _| ws.settings.updates.auto_download = false);
        open_card(&trek, cx);
        trek.click(cx, "updater-skip");
        trek.render(cx);
        assert!(!trek.visible(cx, "update-card"));
        assert!(!trek.visible(cx, "updater"), "the row is gone");
        trek.update(cx, |ws, cx| {
            ws.navigate(Route::Settings(SettingsPage::Updates), cx)
        });
        trek.render(cx);
        trek.click(cx, "update-details");
        trek.render(cx);
        assert!(trek.visible(cx, "update-card"));
        trek.press(cx, "escape");

        trek.update(cx, |ws, cx| {
            ws.navigate(Route::Draft { project: None }, cx);
            ws.updater.status = UpdateStatus::Available {
                version: "99.0.1".into(),
            };
        });
        trek.render(cx);
        assert!(trek.visible(cx, "updater"), "a newer one is offered");
    });
}

/// Where Trek can't replace itself there's no row, and Settings says why on the card.
#[test]
fn a_place_trek_cant_update_from_has_its_card_in_settings() {
    run(async |cx| {
        let trek = open(cx);
        trek.update(cx, |ws, cx| {
            ws.blocked = Some(Some(Blocker::ReadOnlyLocation));
            ws.navigate(Route::Settings(SettingsPage::Updates), cx);
        });
        trek.render(cx);
        trek.click(cx, "update-details");
        trek.render(cx);
        assert!(trek.visible(cx, "update-card"));
        let card = trek.read(cx, |ws, cx| ws.update_card(false, cx));
        assert_eq!(card.head, "Trek can't update from here");
        assert!(!card.line.is_empty());
    });
}

/// A window with no room for the painting keeps every word and button.
#[test]
fn a_small_window_keeps_the_words() {
    run(async |cx| {
        let trek = open(cx);
        offer(&trek, cx, ready());
        open_card(&trek, cx);
        let wide = trek.bounds(cx, "update-card").unwrap().size.width;
        cx.simulate_window_resize(trek.window, size(px(700.), px(440.)));
        trek.render(cx);
        trek.render(cx);
        let card = trek.bounds(cx, "update-card").expect("still there");
        assert!(card.size.width < wide && card.size.width <= px(652.));
        assert!(card.size.height <= px(392.));
        for id in ["updater-action", "updater-later", "updater-cross"] {
            let at = trek.bounds(cx, id).unwrap_or_else(|| panic!("{id}"));
            assert!(card.contains(&at.center()), "{id}");
        }
    });
}

/// Restart: the painting spreads first, and only when it's all over the window does the update go
/// in. One that can't go in leaves the card saying so, with the painting off it.
#[test]
fn the_painting_covers_the_window_and_then_the_update_goes_in() {
    run(async |cx| {
        let trek = open(cx);
        moving(cx);
        offer(&trek, cx, ready());
        open_card(&trek, cx);
        frame(&trek, cx, 2000);
        trek.click(cx, "updater-action");
        trek.wait_until(cx, "the painting", |trek, cx| {
            trek.render(cx);
            trek.visible(cx, "update-cover")
        })
        .await;
        frame(&trek, cx, 300);
        assert!(trek.visible(cx, "update-cover"));
        assert_eq!(trek.read(cx, |ws, _| ws.updater.status.clone()), ready());
        trek.wait_until(cx, "the install", |trek, cx| {
            frame(trek, cx, 100);
            trek.read(cx, |ws, _| ws.updater.status != ready())
        })
        .await;
        let status = trek.read(cx, |ws, _| ws.updater.status.clone());
        assert!(
            matches!(&status, UpdateStatus::Failed(why) if why.shown().contains(INSTALL_BLOCKED)),
            "{status:?}"
        );
        trek.render(cx);
        assert!(!trek.visible(cx, "update-cover"));
        assert!(trek.visible(cx, "update-card"));
    });
}

/// Escape while it spreads: no restart.
#[test]
fn escape_calls_the_restart_off_while_the_painting_spreads() {
    run(async |cx| {
        let trek = open(cx);
        moving(cx);
        offer(&trek, cx, ready());
        open_card(&trek, cx);
        frame(&trek, cx, 2000);
        trek.click(cx, "updater-action");
        trek.wait_until(cx, "the painting", |trek, cx| {
            trek.render(cx);
            trek.visible(cx, "update-cover")
        })
        .await;
        trek.press(cx, "escape");
        for _ in 0..12 {
            frame(&trek, cx, 100);
        }
        assert!(!trek.visible(cx, "update-cover"));
        assert!(!trek.visible(cx, "update-card"));
        assert_eq!(trek.read(cx, |ws, _| ws.updater.status.clone()), ready());
    });
}

/// A turn that starts while it spreads isn't cut off by an Install now that had nothing to stop.
#[test]
fn work_that_starts_while_the_painting_spreads_holds_the_restart() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.send(cx, "hello");
        trek.wait_done(cx, &id, RunState::Idle).await;
        moving(cx);
        offer(
            &trek,
            cx,
            match ready() {
                UpdateStatus::Ready { version, staged } => {
                    UpdateStatus::RestartPending { version, staged }
                }
                other => other,
            },
        );
        open_card(&trek, cx);
        frame(&trek, cx, 2000);
        trek.click(cx, "updater-now");
        trek.wait_until(cx, "the painting", |trek, cx| {
            trek.render(cx);
            trek.visible(cx, "update-cover")
        })
        .await;
        trek.update(cx, |ws, cx| {
            ws.send_to(&id, "mock:questions".into(), vec![], cx)
        });
        trek.wait_needs_you(cx, &id).await;
        for _ in 0..12 {
            frame(&trek, cx, 100);
        }
        assert!(!trek.visible(cx, "update-cover"));
        assert!(trek.visible(cx, "update-card"));
        assert!(matches!(
            trek.read(cx, |ws, _| ws.updater.status.clone()),
            UpdateStatus::RestartPending { .. }
        ));
    });
}

/// With less motion asked for, the update goes in at once, as before.
#[test]
fn no_painting_covers_the_window_with_reduce_motion() {
    run(async |cx| {
        let trek = open(cx);
        offer(&trek, cx, ready());
        open_card(&trek, cx);
        trek.click(cx, "updater-action");
        assert!(trek.read(cx, |ws, _| matches!(
            ws.updater.status,
            UpdateStatus::Failed(_)
        )));
    });
}

fn making(trek: &Trek, cx: &mut TestAppContext, tweak: impl FnOnce(&mut Covered)) -> Making {
    let mut was = trek.window(cx, |window, cx| Covered::of(window, cx));
    tweak(&mut was);
    let making = trek
        .read(cx, |ws, _| {
            Making::at_launch(Some(&was), trek_core::VERSION, &ws.settings)
        })
        .expect("a painting for this launch");
    making.wait();
    making
}

fn reveal(trek: &Trek, cx: &mut TestAppContext, tweak: impl FnOnce(&mut Covered)) {
    let making = making(trek, cx, tweak);
    let reveal = cx.read(|cx| trek.root.read(cx).reveal.clone());
    reveal.update(cx, |r, cx| r.begin(making, cx));
    trek.render(cx);
}

fn revealing(trek: &Trek, cx: &mut TestAppContext) -> bool {
    cx.run_until_parked();
    cx.read(|cx| trek.root.read(cx).reveal.read(cx).showing())
}

/// The painting clears by itself, and a key, a press or a scroll ends it at once and still does
/// what it does.
#[test]
fn the_painting_clears_or_gives_way_to_the_first_key_press_or_scroll() {
    run(async |cx| {
        let trek = open(cx);
        moving(cx);
        reveal(&trek, cx, |_| {});
        assert!(revealing(&trek, cx));
        assert!(trek.read(cx, |ws, _| ws.overlay_open));
        frame(&trek, cx, 900);
        assert!(revealing(&trek, cx), "partway");
        frame(&trek, cx, 500);
        trek.render(cx);
        assert!(!revealing(&trek, cx), "gone by itself");
        assert!(!trek.read(cx, |ws, _| ws.overlay_open));

        reveal(&trek, cx, |_| {});
        trek.type_live(cx, "h");
        assert!(!revealing(&trek, cx));
        assert_eq!(trek.composer_text(cx), "h", "the key was typed");

        // A key that opens something over the window: that stays.
        reveal(&trek, cx, |_| {});
        trek.press_live(cx, "secondary-k");
        trek.render(cx);
        assert!(!revealing(&trek, cx));
        assert!(trek.read(cx, |ws, _| ws.overlay_open));
        trek.press_live(cx, "escape");
        trek.render(cx);

        offer(&trek, cx, found());
        reveal(&trek, cx, |_| {});
        trek.click(cx, "updater");
        trek.render(cx);
        assert!(!revealing(&trek, cx));
        frame(&trek, cx, 300);
        assert!(trek.visible(cx, "update-card"), "the click was a click");
        trek.press(cx, "escape");

        reveal(&trek, cx, |_| {});
        trek.window(cx, |window, cx| {
            let wheel = gpui_kit::ScrollWheelEvent {
                position: point(px(600.), px(300.)),
                delta: gpui_kit::ScrollDelta::Pixels(point(px(0.), px(-40.))),
                ..Default::default()
            };
            _ = window.dispatch_event(gpui_kit::InputEvent::to_platform_input(wheel), cx);
        });
        assert!(!revealing(&trek, cx));
    });
}

/// A launch whose window isn't the one the painting was made for, or that wants less motion, opens
/// as any other.
#[test]
fn no_painting_where_it_doesnt_fit() {
    run(async |cx| {
        let trek = open(cx);
        moving(cx);
        reveal(&trek, cx, |was| was.width += 40.);
        assert!(!revealing(&trek, cx), "another size");
        reveal(&trek, cx, |was| was.dark = !was.dark);
        assert!(!revealing(&trek, cx), "the other theme");
        // Not made in time for the first frame: not waited for, and not shown late.
        let root = cx.read(|cx| trek.root.read(cx).reveal.clone());
        root.update(cx, |r, cx| r.begin(Making::default(), cx));
        frame(&trek, cx, 16);
        assert!(!revealing(&trek, cx), "not ready");
        cx.update(|cx| cx.set_reduce_motion(true));
        reveal(&trek, cx, |_| {});
        assert!(!revealing(&trek, cx), "less motion");
        let still = trek.read(cx, |ws, _| {
            let mut s = ws.settings.clone();
            s.appearance.reduce_motion = true;
            Making::at_launch(None, trek_core::VERSION, &ws.settings).is_none()
                && Making::at_launch(
                    Some(&Covered {
                        dark: true,
                        width: 800.,
                        height: 600.,
                        scale: 2.,
                    }),
                    trek_core::VERSION,
                    &s,
                )
                .is_none()
        });
        assert!(still);
    });
}

fn updated(to: &str) -> Option<Updated> {
    Some(Updated {
        from: "0.1.0".into(),
        to: to.into(),
        at: now_ms(),
    })
}

/// After an update the sidebar says so until the user has looked, from the first frame (the notes
/// come later). Another version's update says nothing.
#[test]
fn the_row_says_trek_was_updated_until_its_been_opened() {
    run(async |cx| {
        let trek = open_with(cx, |s| {
            s.updates.seen_notes = "0.1.0".into();
            s.updates.updated = updated(trek_core::VERSION);
        });
        assert!(trek.visible(cx, "updater"));
        // Trek looks for the next one as it starts: the row stays through that.
        trek.update(cx, |ws, cx| {
            ws.updater.status = UpdateStatus::Checking;
            cx.notify();
        });
        trek.render(cx);
        open_card(&trek, cx);
        let card = trek.read(cx, |ws, cx| ws.update_card(true, cx));
        assert_eq!(card.head, "What's new");
        assert_eq!(card.line, "Installed today. You had 0.1.0.");
        assert_eq!(card.version, trek_core::VERSION);
        trek.press(cx, "escape");
        trek.render(cx);
        assert!(trek.visible(cx, "updater"), "its notes hadn't come");
        trek.update(cx, |ws, cx| {
            ws.updater.changelog = vec![trek_core::changelog::Release {
                version: trek_core::update::current_version(),
                notes: NOTES.into(),
                date: String::new(),
                url: String::new(),
                prerelease: false,
            }];
            cx.notify();
        });
        trek.render(cx);
        open_card(&trek, cx);
        // All of it, then Escape back to the card and Escape away.
        trek.click(cx, "updater-everything");
        trek.render(cx);
        assert!(trek.visible(cx, "updater-notes"));
        trek.press(cx, "escape");
        trek.render(cx);
        assert!(trek.visible(cx, "update-card") && !trek.visible(cx, "updater-notes"));
        trek.press(cx, "escape");
        trek.render(cx);
        assert!(!trek.visible(cx, "update-card"));
        assert!(!trek.visible(cx, "updater"), "seen");

        let trek = open_with(cx, |s| {
            s.updates.seen_notes = "0.1.0".into();
            s.updates.updated = updated("0.0.9");
        });
        assert!(!trek.visible(cx, "updater"));
    });
}

/// The toast is for a sidebar that isn't there to say it.
#[test]
fn a_toast_says_it_only_with_the_sidebar_away() {
    run(async |cx| {
        let trek = open(cx);
        let said = toasts(&trek, cx);
        trek.update(cx, |ws, cx| ws.updated("0.1.0".into(), cx));
        assert!(said.borrow().is_empty(), "{:?}", said.borrow());
        assert!(trek.read(cx, |ws, _| ws.updated_from().is_some()));
        trek.update(cx, |ws, cx| {
            ws.put_sidebar(true);
            ws.updated("0.1.0".into(), cx)
        });
        assert_eq!(said.borrow().len(), 1);
    });
}

/// What waits for work says so on the card, not in a toast over it as well.
#[test]
fn the_card_says_what_the_restart_waits_for_and_no_toast_does() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.send(cx, "mock:questions");
        trek.wait_needs_you(cx, &id).await;
        offer(&trek, cx, ready());
        let said = toasts(&trek, cx);
        open_card(&trek, cx);
        trek.update(cx, |ws, cx| ws.run_update_action(UpdateAction::Restart, cx));
        trek.render(cx);
        assert!(trek.visible(cx, "update-card"));
        assert!(matches!(
            trek.read(cx, |ws, _| ws.updater.status.clone()),
            UpdateStatus::RestartPending { .. }
        ));
        assert!(said.borrow().is_empty(), "{:?}", said.borrow());
    });
}
