//! The sidebar, inbox first: what needs the user and what finished unread sit in the Inbox under
//! the nav, two lines each; every other thread is a line in its project (at work with its clock),
//! the quiet ones capped until opened. Projects sit under their own label; Study's sessions,
//! other machines and the phone each have a section of their own; every row's count or time ends
//! on one right-hand column.

mod common;

use common::{Trek, mock, open, open_with, run, toasts};
use gpui_kit::{AppContext as _, TestAppContext};
use trek_app::pr_card::{Card, Check, CheckState, Kind, Phase};
use trek_app::workspace::{Route, Scope};
use trek_core::store::now_ms;
use trek_core::{Effort, HandHolding, RunState};

/// A seen, unsettled thread in the harness project, `older_by` ms old.
fn quiet(trek: &Trek, cx: &mut TestAppContext, title: &str, older_by: i64) -> String {
    trek.update(cx, |ws, cx| {
        let mut t = ws
            .store
            .create_thread(
                Some(&trek.project),
                mock(),
                None,
                Effort::Medium,
                HandHolding::Auto,
            )
            .expect("thread");
        t.title = title.into();
        t.updated_at = now_ms() - older_by;
        t.last_seen_at = t.updated_at;
        ws.store.save_thread(&t).expect("save");
        ws.reload(cx);
        t.id
    })
}

fn project_of(trek: &Trek, cx: &TestAppContext, id: &str) -> String {
    trek.read(cx, |ws, _| {
        ws.thread(id).unwrap().project_id.clone().unwrap()
    })
}

#[test]
fn quiet_threads_fold_into_a_project_group_capped_at_three() {
    run(async |cx| {
        let trek = open(cx);
        let ids: Vec<String> = (0..5)
            .map(|i| quiet(&trek, cx, &format!("Quiet {i}"), i as i64 * 60_000))
            .collect();
        trek.render(cx);
        let pid = project_of(&trek, cx, &ids[0]);
        // The newest three stay out; the rest wait behind "Show 2 more". None is a card.
        for (i, id) in ids.iter().enumerate() {
            assert_eq!(
                trek.visible(cx, format!("live-line-{id}")),
                i < 3,
                "quiet {i}"
            );
            assert!(
                !trek.visible(cx, format!("inbox-{id}")),
                "quiet {i} isn't in the Inbox"
            );
        }
        assert!(trek.visible(cx, format!("live-proj-head-{pid}")));
        assert!(trek.visible(cx, format!("live-more-{pid}")));
        trek.click(cx, format!("live-more-{pid}"));
        trek.render(cx);
        for id in &ids {
            assert!(trek.visible(cx, format!("live-line-{id}")));
        }
        trek.click(cx, format!("live-less-{pid}"));
        trek.render(cx);
        assert!(!trek.visible(cx, format!("live-line-{}", ids[4])));
    });
}

#[test]
fn what_needs_you_goes_to_the_inbox_and_what_works_stays_in_its_project() {
    run(async |cx| {
        let trek = open(cx);
        for i in 0..4 {
            quiet(&trek, cx, &format!("Quiet {i}"), i as i64 * 60_000);
        }
        let asking = quiet(&trek, cx, "Asking", 10_000);
        let working = quiet(&trek, cx, "Working", 20_000);
        trek.update(cx, |ws, cx| {
            ws.store
                .update_thread(&asking, |t| t.run_state = RunState::NeedsYou)
                .unwrap();
            ws.store
                .update_thread(&working, |t| t.run_state = RunState::Working)
                .unwrap();
            ws.reload(cx);
        });
        trek.render(cx);
        assert!(
            trek.visible(cx, format!("inbox-{asking}")),
            "the approval is in the Inbox"
        );
        assert!(
            !trek.visible(cx, format!("live-line-{asking}")),
            "and out of its project while it's there"
        );
        assert!(
            trek.visible(cx, format!("live-line-{working}")),
            "the running turn stays in its project"
        );
        assert!(
            trek.visible(cx, format!("live-line-working-{working}")),
            "with its clock"
        );
        assert!(!trek.visible(cx, format!("inbox-{working}")));
        // At work, it's on show past the three quiet lines a project shows.
        let pid = project_of(&trek, cx, &working);
        assert!(trek.visible(cx, format!("live-more-{pid}")));
        let head = trek
            .bounds(cx, format!("live-proj-head-{pid}"))
            .unwrap()
            .origin
            .y;
        let row = trek
            .bounds(cx, format!("live-line-{working}"))
            .unwrap()
            .origin
            .y;
        assert!(head < row, "under its project's header");
    });
}

#[test]
fn unread_and_open_lines_are_never_hidden() {
    run(async |cx| {
        let trek = open(cx);
        let ids: Vec<String> = (0..5)
            .map(|i| quiet(&trek, cx, &format!("Quiet {i}"), i as i64 * 60_000))
            .collect();
        // The oldest has news: it's in the Inbox, whatever the three a project shows.
        trek.update(cx, |ws, cx| {
            ws.store
                .update_thread(&ids[4], |t| t.last_seen_at = t.updated_at - 1)
                .unwrap();
            ws.reload(cx);
        });
        // The open thread stays out even though it's seen and old.
        trek.update(cx, |ws, cx| ws.navigate(Route::Thread(ids[3].clone()), cx));
        trek.render(cx);
        assert!(
            trek.visible(cx, format!("inbox-finished-{}", ids[4])),
            "unread is never capped away"
        );
        assert!(
            trek.visible(cx, format!("live-line-{}", ids[3])),
            "the open thread stays"
        );
        assert!(
            !trek.visible(cx, format!("live-line-{}", ids[2])),
            "a seen old one hides"
        );
    });
}

#[test]
fn opening_a_live_group_doesnt_open_the_settled_one() {
    run(async |cx| {
        let trek = open(cx);
        for i in 0..4 {
            quiet(&trek, cx, &format!("Quiet {i}"), i as i64 * 60_000);
        }
        let settled = quiet(&trek, cx, "Settled", 5 * 60_000);
        for i in 0..5 {
            let id = quiet(&trek, cx, &format!("Settled {i}"), (6 + i) as i64 * 60_000);
            trek.update(cx, |ws, cx| {
                ws.store
                    .update_thread(&id, |t| t.settled_at = Some(t.updated_at))
                    .unwrap();
                ws.reload(cx);
            });
        }
        trek.update(cx, |ws, cx| {
            ws.store
                .update_thread(&settled, |t| t.settled_at = Some(t.updated_at))
                .unwrap();
            ws.reload(cx);
            ws.settled_open = true;
            cx.notify();
        });
        let pid = project_of(&trek, cx, &settled);
        trek.render(cx);
        // Settled shows its five; opening the live group leaves it capped.
        assert!(trek.visible(cx, format!("live-more-{pid}")));
        trek.click(cx, format!("live-more-{pid}"));
        trek.render(cx);
        let settled_ids = trek.read(cx, |ws, _| {
            ws.threads
                .iter()
                .filter(|t| t.settled_at.is_some() && t.project_id.as_deref() == Some(pid.as_str()))
                .map(|t| t.id.clone())
                .collect::<Vec<_>>()
        });
        let shown = settled_ids
            .iter()
            .filter(|id| trek.visible(cx, format!("line-{id}")))
            .count();
        assert_eq!(shown, 5, "the settled group still caps at five");
    });
}

#[test]
fn folding_a_group_hides_its_rows_but_not_what_waits_on_you() {
    run(async |cx| {
        let trek = open(cx);
        let ids: Vec<String> = (0..4)
            .map(|i| quiet(&trek, cx, &format!("Quiet {i}"), i as i64 * 60_000))
            .collect();
        let asking = quiet(&trek, cx, "Asking", 10_000);
        trek.update(cx, |ws, cx| {
            ws.store
                .update_thread(&asking, |t| t.run_state = RunState::NeedsYou)
                .unwrap();
            ws.store
                .update_thread(&ids[3], |t| t.last_seen_at = t.updated_at - 1)
                .unwrap();
            ws.reload(cx);
        });
        let pid = project_of(&trek, cx, &asking);
        trek.render(cx);
        // The row sits in the Inbox, above the projects; its project keeps the quiet lines.
        assert!(trek.visible(cx, format!("inbox-{asking}")));
        assert!(trek.visible(cx, format!("live-proj-head-{pid}")));
        trek.click(cx, format!("live-fold-{pid}"));
        trek.render(cx);
        // Folded: the project's rows away, the header still there, and what asks still asks.
        for id in &ids {
            assert!(!trek.visible(cx, format!("live-line-{id}")));
        }
        assert!(trek.visible(cx, format!("inbox-{asking}")));
        assert!(trek.visible(cx, format!("live-proj-head-{pid}")));
        // What's at work stays in view in a folded project (off the sidebar, so its rows don't
        // hold their places under the pointer).
        move_pointer(
            &trek,
            cx,
            gpui_kit::point(gpui_kit::px(900.), gpui_kit::px(400.)),
        );
        trek.update(cx, |ws, cx| {
            ws.store
                .update_thread(&ids[0], |t| t.run_state = RunState::Working)
                .unwrap();
            ws.reload(cx);
        });
        trek.render(cx);
        assert!(trek.visible(cx, format!("live-line-working-{}", ids[0])));
        assert!(!trek.visible(cx, format!("live-line-{}", ids[1])));
        trek.click(cx, format!("live-fold-{pid}"));
        trek.render(cx);
        assert!(trek.visible(cx, format!("inbox-{asking}")));
        assert!(trek.visible(cx, format!("live-line-{}", ids[0])));
    });
}

/// "New thread here" lies over its project's header: a click on it opens a draft in the project
/// and leaves the project open.
#[test]
fn new_thread_here_leaves_its_project_open() {
    run(async |cx| {
        let trek = open(cx);
        let id = quiet(&trek, cx, "Quiet", 0);
        let pid = project_of(&trek, cx, &id);
        trek.render(cx);
        let head = trek.bounds(cx, format!("live-proj-head-{pid}")).unwrap();
        move_pointer(&trek, cx, head.center());
        trek.render(cx);
        trek.click(cx, format!("live-proj-new-{pid}"));
        trek.render(cx);
        assert!(matches!(
            trek.read(cx, |ws, _| ws.route.clone()),
            Route::Draft { project: Some(_) }
        ));
        assert!(trek.visible(cx, format!("live-line-{id}")));
    });
}

/// `id`'s composer is left holding `text`, as if typed there and put away.
fn leave_unsent(trek: &Trek, cx: &mut TestAppContext, id: &str, text: &str) {
    let key = format!("thread:{id}");
    trek.update(cx, |ws, cx| {
        let now = std::time::Instant::now();
        ws.note_unsent(&Scope::Main, &key, text, vec![], now, cx)
    });
}

/// What `id` says to a screen reader (its accessible value).
fn spoken(trek: &Trek, cx: &mut TestAppContext, id: String) -> Option<String> {
    cx.run_until_parked();
    trek.window(cx, |window, _| {
        window
            .try_find(id)
            .and_then(|e| e.value().map(str::to_string))
    })
}

/// A message typed in a thread and left there unsent: a pencil at the right of its row, before the
/// time, once the user has moved away; none on the thread on screen, none once it's sent.
#[test]
fn a_pencil_marks_a_thread_left_with_a_message() {
    run(async |cx| {
        let trek = open(cx);
        let left = quiet(&trek, cx, "Fix the login", 0);
        let other = quiet(&trek, cx, "Other", 1_000);
        let pencil = format!("live-line-unsent-{left}");
        trek.update(cx, |ws, cx| ws.navigate(Route::Thread(left.clone()), cx));
        trek.render(cx);
        trek.type_text(cx, "half a thought");
        trek.render(cx);
        assert!(!trek.visible(cx, pencil.clone()), "not on the open thread");

        trek.update(cx, |ws, cx| ws.navigate(Route::Thread(other.clone()), cx));
        trek.render(cx);
        assert!(trek.visible(cx, pencil.clone()), "left with a message");
        assert_eq!(
            spoken(&trek, cx, pencil.clone()).as_deref(),
            Some("Not sent")
        );
        assert!(!trek.visible(cx, format!("live-line-unsent-{other}")));
        // Right before the time; the state column stays empty.
        let row = trek.bounds(cx, format!("live-line-{left}")).unwrap();
        let mark = trek.bounds(cx, pencil.clone()).unwrap();
        let time = trek.bounds(cx, format!("live-line-time-{left}")).unwrap();
        assert!(
            mark.left() > row.left() + row.size.width / 2.,
            "{mark:?} {row:?}"
        );
        assert!(mark.right() < time.left());
        for state in ["unseen", "pinned", "snoozed", "at-work"] {
            assert!(
                !trek.visible(cx, format!("live-line-{state}-{left}")),
                "{state}"
            );
        }

        // Back on it: the message is in its composer, and no pencil.
        trek.update(cx, |ws, cx| ws.navigate(Route::Thread(left.clone()), cx));
        trek.render(cx);
        assert_eq!(trek.composer_text(cx), "half a thought");
        assert!(!trek.visible(cx, pencil.clone()));
        // Sent, there's nothing left behind.
        trek.press(cx, "enter");
        trek.update(cx, |ws, cx| ws.navigate(Route::Thread(other.clone()), cx));
        trek.render(cx);
        assert!(!trek.visible(cx, pencil.clone()), "gone once sent");
        assert!(!trek.read(cx, |ws, _| ws.holds_unsent(&left)));
    });
}

/// A new thread left with a message has "Keep writing" on its project's header, folded too, where
/// the + or the count was; it goes back to the message. None while it's on screen, none once it's
/// sent.
#[test]
fn a_project_left_with_a_draft_says_keep_writing() {
    run(async |cx| {
        let trek = open(cx);
        let id = quiet(&trek, cx, "Quiet", 0);
        let pid = project_of(&trek, cx, &id);
        let keep = format!("live-proj-keep-{pid}");
        let go = |cx: &mut TestAppContext, route: Route| {
            trek.update(cx, |ws, cx| ws.navigate(route, cx));
            trek.render(cx);
        };
        let project = Some(trek.project.clone());
        go(cx, Route::Draft { project });
        trek.type_text(cx, "half a thought");
        trek.render(cx);
        assert!(!trek.visible(cx, keep.clone()), "not while on screen");

        go(cx, Route::Thread(id.clone()));
        assert!(trek.visible(cx, keep.clone()), "left with a message");
        assert!(
            !trek.visible(cx, format!("live-proj-new-{pid}")),
            "in the +'s place"
        );
        let row = trek.bounds(cx, format!("live-proj-head-{pid}")).unwrap();
        let words = trek.bounds(cx, keep.clone()).unwrap();
        assert!(words.right() < row.right(), "{words:?} {row:?}");
        for folded in [true, false] {
            trek.click(cx, format!("live-fold-{pid}"));
            trek.render(cx);
            assert_eq!(trek.visible(cx, format!("live-line-{id}")), !folded);
            assert!(trek.visible(cx, keep.clone()), "folded: {folded}");
            assert!(!trek.visible(cx, format!("live-proj-count-{pid}")));
        }

        trek.click(cx, keep.clone());
        trek.render(cx);
        assert_eq!(trek.composer_text(cx), "half a thought");
        assert!(!trek.visible(cx, keep.clone()), "on screen again");
        assert!(
            trek.visible(cx, format!("live-proj-new-{pid}")),
            "the + is back"
        );
        trek.press(cx, "enter");
        go(cx, Route::Thread(id));
        assert!(!trek.visible(cx, keep), "gone once sent");
    });
}

/// "No project" has no header without a thread, but for as long as its draft holds a message.
#[test]
fn a_draft_in_no_project_keeps_its_header_on_show() {
    run(async |cx| {
        let trek = open(cx);
        let (head, keep) = ("live-proj-head-", "live-proj-keep-");
        let hold = |cx: &mut TestAppContext, text: &str| {
            trek.update(cx, |ws, cx| {
                let now = std::time::Instant::now();
                ws.note_unsent(&Scope::Main, "draft:", text, vec![], now, cx)
            });
            trek.render(cx);
        };
        let id = quiet(&trek, cx, "Quiet", 0);
        trek.update(cx, |ws, cx| ws.navigate(Route::Thread(id), cx));
        trek.render(cx);
        assert!(!trek.visible(cx, head));
        hold(cx, "half a thought");
        assert!(trek.visible(cx, head) && trek.visible(cx, keep));
        hold(cx, "");
        assert!(!trek.visible(cx, head) && !trek.visible(cx, keep));
    });
}

/// A new thread in a folder inside the project is the project's: "Keep writing" goes to that
/// folder, where the + would open an empty one.
#[test]
fn keep_writing_goes_back_to_a_folder_inside_the_project() {
    run(async |cx| {
        let trek = open(cx);
        let id = quiet(&trek, cx, "Quiet", 0);
        let keep = format!("live-proj-keep-{}", project_of(&trek, cx, &id));
        let inside = trek.project.join("inside");
        std::fs::create_dir_all(&inside).unwrap();
        let project = Some(inside);
        let draft = Route::Draft { project };
        trek.update(cx, |ws, cx| ws.navigate(draft.clone(), cx));
        trek.render(cx);
        trek.type_text(cx, "half a thought");
        trek.update(cx, |ws, cx| ws.navigate(Route::Thread(id), cx));
        trek.render(cx);
        trek.click(cx, keep.clone());
        trek.render(cx);
        assert!(trek.read(cx, |ws, _| ws.route == draft));
        assert_eq!(trek.composer_text(cx), "half a thought");
        assert!(!trek.visible(cx, keep));
    });
}

/// A folder that's in the list only for its threads stays while its new thread holds a message,
/// an attachment alone included, and goes with it.
#[test]
fn a_folder_without_threads_stays_while_its_draft_holds_a_message() {
    run(async |cx| {
        let trek = open(cx);
        let id = quiet(&trek, cx, "Quiet", 0);
        let pid = project_of(&trek, cx, &id);
        let (head, keep) = (
            format!("live-proj-head-{pid}"),
            format!("live-proj-keep-{pid}"),
        );
        trek.update(cx, |ws, cx| {
            ws.settings.user_projects.clear();
            ws.navigate(Route::Basecamp, cx);
            ws.settle(&id, cx);
        });
        trek.render(cx);
        assert!(!trek.visible(cx, head.clone()), "nothing to show it for");
        let key = format!("draft:{}", trek.project.display());
        let hold = |cx: &mut TestAppContext, images: Vec<std::path::PathBuf>| {
            trek.update(cx, |ws, cx| {
                let now = std::time::Instant::now();
                ws.note_unsent(&Scope::Main, &key, "", images, now, cx)
            });
            trek.render(cx);
        };
        hold(cx, vec![trek.project.join("a.png")]);
        assert!(trek.visible(cx, head.clone()) && trek.visible(cx, keep));
        hold(cx, vec![]);
        assert!(!trek.visible(cx, head));
    });
}

/// Cleared rather than sent, the pencil goes too; spaces alone are no message.
#[test]
fn a_message_cleared_takes_its_pencil_with_it() {
    run(async |cx| {
        let trek = open(cx);
        let id = quiet(&trek, cx, "Quiet", 0);
        let other = quiet(&trek, cx, "Other", 1_000);
        let pencil = format!("live-line-unsent-{id}");
        let go = |trek: &Trek, cx: &mut TestAppContext, to: &str| {
            trek.update(cx, |ws, cx| ws.navigate(Route::Thread(to.to_string()), cx));
            trek.render(cx);
        };
        go(&trek, cx, &id);
        trek.type_text(cx, "something");
        go(&trek, cx, &other);
        assert!(trek.visible(cx, pencil.clone()));
        // Back, every word taken out again.
        go(&trek, cx, &id);
        trek.press(cx, "secondary-a");
        trek.press(cx, "backspace");
        assert_eq!(trek.composer_text(cx), "");
        go(&trek, cx, &other);
        assert!(!trek.visible(cx, pencil.clone()), "cleared");
        // Spaces alone.
        go(&trek, cx, &id);
        trek.type_text(cx, "   ");
        go(&trek, cx, &other);
        assert!(!trek.visible(cx, pencil.clone()), "spaces alone");
        // An image alone is a message: the pencil comes, and goes with the image.
        go(&trek, cx, &id);
        let image = trek.project.join("shot.png");
        image::RgbaImage::from_pixel(4, 4, image::Rgba([90, 140, 200, 255]))
            .save(&image)
            .unwrap();
        let composer = cx.read(|cx| trek.root.read(cx).composer.clone());
        trek.window(cx, |window, cx| {
            composer.update(cx, |c, cx| c.set_text("", window, cx))
        });
        composer.update(cx, |c, cx| c.attach_image(image.clone(), cx));
        trek.render(cx);
        go(&trek, cx, &other);
        assert!(trek.visible(cx, pencil.clone()), "an image alone");
        go(&trek, cx, &id);
        composer.update(cx, |c, cx| c.remove_attachment(&image, cx));
        trek.render(cx);
        go(&trek, cx, &other);
        assert!(!trek.visible(cx, pencil.clone()), "its image taken off");
    });
}

/// A thread on screen anywhere has no pencil: in either pane of a split, or in a window of its
/// own. What was typed in that window and left there comes to the main window with the thread
/// once the window closes, and the pencil says so meanwhile.
#[test]
fn a_thread_on_screen_anywhere_has_no_pencil() {
    run(async |cx| {
        let trek = open(cx);
        let a = quiet(&trek, cx, "Left", 0);
        let b = quiet(&trek, cx, "Right", 1_000);
        let c = quiet(&trek, cx, "Elsewhere", 2_000);
        leave_unsent(&trek, cx, &a, "for the left");
        leave_unsent(&trek, cx, &b, "for the right");
        trek.update(cx, |ws, cx| {
            ws.navigate(Route::Thread(a.clone()), cx);
            ws.open_beside(&b, cx);
        });
        trek.render(cx);
        trek.render(cx);
        assert!(trek.read(cx, |ws, _| ws.split_live().is_some()), "a split");
        assert!(
            !trek.visible(cx, format!("live-line-unsent-{a}")),
            "the left pane's"
        );
        assert!(
            !trek.visible(cx, format!("live-line-unsent-{b}")),
            "the right pane's"
        );
        trek.update(cx, |ws, cx| {
            ws.close_pane(trek_app::workspace::split::Pane::Right, cx);
            ws.navigate(Route::Thread(c.clone()), cx);
        });
        trek.render(cx);
        assert!(trek.visible(cx, format!("live-line-unsent-{a}")));

        // In a window of its own: typed there, no pencil while the window is open.
        let own = trek.open_thread_window(cx, &c);
        let window_composer = cx
            .update_window(own, |root, _, cx| {
                let view = root
                    .downcast::<gpui_kit::component::Root>()
                    .expect("root")
                    .read(cx)
                    .view()
                    .clone();
                view.downcast::<trek_app::thread_window::ThreadWindow>()
                    .expect("a thread window")
                    .read(cx)
                    .composer()
                    .clone()
            })
            .expect("window");
        cx.update_window(own, |_, window, cx| {
            window_composer.update(cx, |c, cx| c.focus(window, cx));
            window.input("typed in its window", cx);
        })
        .expect("window");
        cx.run_until_parked();
        trek.update(cx, |ws, cx| ws.navigate(Route::Thread(a.clone()), cx));
        trek.render(cx);
        assert!(trek.read(cx, |ws, _| ws.holds_unsent(&c)));
        assert!(
            !trek.visible(cx, format!("live-line-unsent-{c}")),
            "its window is open"
        );
        // Closed, the pencil; opened in the main window, the words are there.
        cx.update_window(own, |_, window, _| window.remove_window())
            .expect("window");
        cx.run_until_parked();
        trek.render(cx);
        assert!(
            trek.visible(cx, format!("live-line-unsent-{c}")),
            "left in a closed window"
        );
        trek.update(cx, |ws, cx| ws.navigate(Route::Thread(c.clone()), cx));
        trek.render(cx);
        assert_eq!(trek.composer_text(cx), "typed in its window");
        assert!(!trek.visible(cx, format!("live-line-unsent-{c}")));
        // Cleared here, it's gone.
        trek.press(cx, "secondary-a");
        trek.press(cx, "backspace");
        trek.update(cx, |ws, cx| ws.navigate(Route::Thread(a.clone()), cx));
        trek.render(cx);
        assert!(!trek.visible(cx, format!("live-line-unsent-{c}")));
        assert!(!trek.read(cx, |ws, _| ws.holds_unsent(&c)));
    });
}

/// The pencil sits beside whatever the state column says: it never takes the place of the
/// agent's state, in a project or in the Inbox.
#[test]
fn the_pencil_sits_beside_every_state() {
    run(async |cx| {
        let trek = open(cx);
        let working = quiet(&trek, cx, "Working", 0);
        let asking = quiet(&trek, cx, "Asking", 1_000);
        let failed = quiet(&trek, cx, "Failed", 2_000);
        let offline = quiet(&trek, cx, "Offline", 3_000);
        let unread = quiet(&trek, cx, "Unread", 4_000);
        let pinned = quiet(&trek, cx, "Pinned", 5_000);
        let plain = quiet(&trek, cx, "Plain", 6_000);
        trek.update(cx, |ws, cx| {
            let set = |id: &str, f: &dyn Fn(&mut trek_core::store::Thread)| {
                ws.store.update_thread(id, f).unwrap();
            };
            set(&working, &|t| t.run_state = RunState::Working);
            set(&asking, &|t| t.run_state = RunState::NeedsYou);
            set(&failed, &|t| t.run_state = RunState::Failed);
            set(&offline, &|t| {
                let mut p = trek_core::limit::Pause::new(
                    "No connection".into(),
                    None,
                    Default::default(),
                    now_ms(),
                    true,
                );
                p.offline = true;
                t.paused = Some(p);
            });
            set(&unread, &|t| t.last_seen_at = t.updated_at - 1);
            set(&pinned, &|t| t.pinned_at = Some(now_ms()));
            ws.reload(cx);
        });
        let all = [
            &working, &asking, &failed, &offline, &unread, &pinned, &plain,
        ];
        for id in all {
            leave_unsent(&trek, cx, id, "left here");
        }
        trek.render(cx);
        // Each state as it was, and the pencil at the right.
        // (thread, what says its state, its row's ids, what ends its first line)
        let cases = [
            (
                &working,
                format!("live-line-working-{working}"),
                "live-line",
                "working",
            ),
            (&asking, format!("inbox-needs-{asking}"), "inbox", "time"),
            (&failed, format!("inbox-failed-{failed}"), "inbox", "time"),
            (
                &offline,
                format!("live-line-offline-{offline}"),
                "live-line",
                "offline",
            ),
            (&unread, format!("inbox-finished-{unread}"), "inbox", "time"),
            (
                &pinned,
                format!("live-line-time-{pinned}"),
                "live-line",
                "time",
            ),
        ];
        for (id, state, row, end) in cases {
            assert!(trek.visible(cx, state.clone()), "{state}");
            let pencil = format!("{row}-unsent-{id}");
            assert!(trek.visible(cx, pencil.clone()), "{pencil}");
            let whole = trek.bounds(cx, format!("{row}-{id}")).unwrap();
            let at = trek.bounds(cx, pencil.clone()).unwrap();
            let end = trek.bounds(cx, format!("{row}-{end}-{id}")).unwrap();
            // An Inbox row's time is on its second line, under the pencil.
            if row == "inbox" {
                assert_eq!(at.right(), end.right(), "{pencil} ends the first line");
                assert!(at.bottom() <= end.top(), "{pencil} over the time");
            } else {
                let gap = end.left() - at.right();
                assert!(
                    gap > px(0.) && gap < px(30.),
                    "{pencil} right before what ends the row: {at:?} {end:?}"
                );
            }
            // On the title's line, not under it.
            assert!(
                at.top() < whole.top() + gpui_kit::px(24.),
                "{pencil} on the first line"
            );
        }
        assert_eq!(
            spoken(&trek, cx, format!("live-line-state-{working}")).as_deref(),
            Some("Working"),
            "its state keeps its word"
        );
        assert!(trek.visible(cx, format!("live-line-unsent-{plain}")));

        // None on the thread on screen, whatever its state.
        for id in all {
            trek.update(cx, |ws, cx| ws.navigate(Route::Thread(id.clone()), cx));
            trek.render(cx);
            for row in ["live-line", "inbox"] {
                assert!(
                    !trek.visible(cx, format!("{row}-unsent-{id}")),
                    "{row} {id}"
                );
            }
        }
    });
}

/// A settled thread shows its pencil in history too.
#[test]
fn a_settled_thread_shows_its_pencil() {
    run(async |cx| {
        let trek = open(cx);
        let id = quiet(&trek, cx, "Settled", 0);
        trek.update(cx, |ws, cx| {
            ws.settle(&id, cx);
            ws.settled_open = true;
            cx.notify();
        });
        leave_unsent(&trek, cx, &id, "left here");
        trek.render(cx);
        assert!(trek.visible(cx, format!("line-{id}")));
        assert!(trek.visible(cx, format!("line-unsent-{id}")));
    });
}

/// An open project shows its + all the time, where its count would be; a folded one shows its
/// count, with the + over it on hover.
#[test]
fn an_open_project_shows_its_plus_and_a_folded_one_its_count() {
    run(async |cx| {
        let trek = open(cx);
        let id = quiet(&trek, cx, "Quiet", 0);
        let pid = project_of(&trek, cx, &id);
        trek.update(cx, |ws, cx| ws.navigate(Route::Thread(id.clone()), cx));
        // The pointer off the sidebar.
        move_pointer(&trek, cx, point(px(900.), px(400.)));
        trek.render(cx);
        assert!(
            trek.visible(cx, format!("live-proj-new-{pid}")),
            "open: the +"
        );
        assert!(!trek.visible(cx, format!("live-proj-count-{pid}")));
        // In the right-hand column, where the count would be.
        let head = trek.bounds(cx, format!("live-proj-head-{pid}")).unwrap();
        let plus = trek.bounds(cx, format!("live-proj-new-{pid}")).unwrap();
        let time = trek.bounds(cx, format!("live-line-time-{id}")).unwrap();
        assert!(plus.right() <= head.right() && plus.left() > time.left() - px(20.));

        trek.click(cx, format!("live-fold-{pid}"));
        move_pointer(&trek, cx, point(px(900.), px(400.)));
        trek.render(cx);
        assert!(
            trek.visible(cx, format!("live-proj-count-{pid}")),
            "folded: the count"
        );
        assert!(!trek.visible(cx, format!("live-proj-new-{pid}")));
        // (Folded, the header may have moved: measured again.)
        let head = trek.bounds(cx, format!("live-proj-head-{pid}")).unwrap();
        move_pointer(&trek, cx, head.center());
        trek.render(cx);
        assert!(
            trek.visible(cx, format!("live-proj-new-{pid}")),
            "over it on hover"
        );
        assert!(!trek.visible(cx, format!("live-proj-count-{pid}")));

        // Open again, its + starts a draft in the project.
        trek.click(cx, format!("live-fold-{pid}"));
        trek.render(cx);
        trek.click(cx, format!("live-proj-new-{pid}"));
        assert!(matches!(
            trek.read(cx, |ws, _| ws.route.clone()),
            Route::Draft { project: Some(_) }
        ));
    });
}

/// A half-written new thread has no row and no mark: its project's + brings its words back,
/// across a restart too.
#[test]
fn a_new_threads_words_come_back_from_its_project() {
    run(async |cx| {
        let db = common::new_project("draft-db").join("trek.sqlite");
        let project = common::new_project("project");
        let start = |cx: &mut TestAppContext| {
            let store = trek_core::store::Store::open(&db).expect("store");
            store.ensure_project(&project).expect("project");
            let mut settings = common::settings();
            settings.user_projects.push(project.display().to_string());
            let (ws, root, window) = common::launch(cx, store, settings);
            let trek = Trek {
                ws,
                root,
                window,
                project: project.clone(),
            };
            trek.render(cx);
            trek
        };
        let trek = start(cx);
        let id = quiet(&trek, cx, "Quiet", 0);
        let pid = project_of(&trek, cx, &id);
        let to_draft = |trek: &Trek, cx: &mut TestAppContext| {
            let project = Some(trek.project.clone());
            trek.update(cx, |ws, cx| ws.navigate(Route::Draft { project }, cx));
            trek.render(cx);
        };
        to_draft(&trek, cx);
        trek.window(cx, |window, cx| {
            let composer = trek.root.read(cx).composer.clone();
            composer.update(cx, |c, cx| c.focus(window, cx))
        });
        trek.type_text(cx, "a new idea");
        trek.update(cx, |ws, cx| ws.navigate(Route::Thread(id.clone()), cx));
        trek.render(cx);
        assert_eq!(trek.composer_text(cx), "");
        trek.click(cx, format!("live-proj-keep-{pid}"));
        trek.render(cx);
        assert_eq!(
            trek.composer_text(cx),
            "a new idea",
            "back with Keep writing"
        );

        // Across a restart.
        trek.update(cx, |ws, cx| ws.navigate(Route::Thread(id.clone()), cx));
        trek.update(cx, |ws, _| ws.save_unsent());
        trek.window(cx, |window, _| window.remove_window());
        let again = start(cx);
        again.click(cx, format!("live-proj-keep-{pid}"));
        again.render(cx);
        assert_eq!(
            again.composer_text(cx),
            "a new idea",
            "back after a restart"
        );
    });
}

#[test]
fn a_second_project_gets_its_own_group() {
    run(async |cx| {
        let trek = open(cx);
        let here = quiet(&trek, cx, "In this project", 0);
        let elsewhere = trek.update(cx, |ws, cx| {
            let other = common::new_project("elsewhere");
            ws.store.ensure_project(&other).unwrap();
            let mut t = ws
                .store
                .create_thread(
                    Some(&other),
                    mock(),
                    None,
                    Effort::Medium,
                    HandHolding::Auto,
                )
                .expect("thread");
            t.title = "Elsewhere".into();
            t.last_seen_at = t.updated_at;
            ws.store.save_thread(&t).unwrap();
            ws.reload(cx);
            t.id
        });
        trek.render(cx);
        for id in [&here, &elsewhere] {
            assert!(trek.visible(cx, format!("live-line-{id}")));
        }
        let (p1, p2) = (
            project_of(&trek, cx, &here),
            project_of(&trek, cx, &elsewhere),
        );
        assert_ne!(p1, p2);
        assert!(
            trek.visible(cx, format!("live-proj-head-{p1}"))
                && trek.visible(cx, format!("live-proj-head-{p2}"))
        );
    });
}

#[test]
fn a_later_turn_doesnt_retitle_a_thread_whose_first_turn_was_cut_off() {
    run(async |cx| {
        let trek = common::open_with(cx, |s| s.general.auto_title = true);
        // A first turn Trek quit in the middle of: no `TurnEnd`, and the title still the first message.
        let first = "We need permission to migrate";
        let id = trek.update(cx, |ws, cx| {
            let mut t = ws
                .store
                .create_thread(
                    Some(&trek.project),
                    mock(),
                    None,
                    Effort::Medium,
                    HandHolding::Auto,
                )
                .expect("thread");
            t.title = trek_core::import_title(first);
            ws.store.save_thread(&t).expect("save");
            common::store_items(
                &ws.store,
                &t.id,
                vec![
                    trek_core::store::Item::User {
                        text: first.into(),
                        images: vec![],
                        at: Some(now_ms()),
                        resume: None,
                        aside: false,
                    },
                    trek_core::store::Item::Notice {
                        text: trek_core::store::INTERRUPTED_BY_QUIT.into(),
                    },
                ],
            );
            ws.reload(cx);
            ws.navigate(Route::Thread(t.id.clone()), cx);
            t.id
        });
        let before = trek.read(cx, |ws, _| ws.thread(&id).unwrap().title.clone());
        assert_eq!(trek.send(cx, "mock:long 1ms"), id);
        trek.wait_done(cx, &id, RunState::Idle).await;
        assert_eq!(
            trek.read(cx, |ws, _| ws.thread(&id).unwrap().title.clone()),
            before,
            "the second prompt doesn't name the thread"
        );
    });
}

#[test]
fn a_titled_thread_keeps_its_title_after_more_turns() {
    run(async |cx| {
        let trek = common::open_with(cx, |s| s.general.auto_title = true);
        let id = trek.send(cx, "mock:permission please");
        trek.wait_needs_you(cx, &id).await;
        let request = trek.request(cx, &id);
        trek.update(cx, |ws, cx| {
            ws.respond(&id, &request, trek_agents::Decision::Allow, cx)
        });
        trek.wait_done(cx, &id, RunState::Idle).await;
        let titled = trek.read(cx, |ws, _| ws.thread(&id).unwrap().title.clone());
        assert_eq!(
            titled, "Apply the schema migrations",
            "the first turn names it"
        );
        trek.send(cx, "explain the startup");
        trek.wait_done(cx, &id, RunState::Idle).await;
        assert_eq!(
            trek.read(cx, |ws, _| ws.thread(&id).unwrap().title.clone()),
            titled
        );
    });
}

/// Where `id`'s row is drawn, whichever kind of row it has.
fn row_y(trek: &Trek, cx: &mut TestAppContext, id: &str) -> Option<gpui_kit::Pixels> {
    trek.bounds(cx, format!("inbox-{id}"))
        .or_else(|| trek.bounds(cx, format!("live-line-{id}")))
        .map(|b| b.origin.y)
}

fn move_pointer(trek: &Trek, cx: &mut TestAppContext, at: gpui_kit::Point<gpui_kit::Pixels>) {
    trek.window(cx, |window, cx| {
        window.dispatch_event(
            gpui_kit::PlatformInput::MouseMove(gpui_kit::MouseMoveEvent {
                position: at,
                pressed_button: None,
                modifiers: Default::default(),
            }),
            cx,
        )
    });
    cx.run_until_parked();
}

#[test]
fn rows_hold_still_under_the_pointer_and_move_once_it_leaves() {
    run(async |cx| {
        let trek = open(cx);
        let quiet_ids: Vec<String> = (0..3)
            .map(|i| quiet(&trek, cx, &format!("Quiet {i}"), (i as i64 + 1) * 60_000))
            .collect();
        // The oldest thread asks: it's on top, the quiet three below it.
        let asking = quiet(&trek, cx, "Asking", 30 * 60_000);
        trek.update(cx, |ws, cx| {
            ws.store
                .update_thread(&asking, |t| t.run_state = RunState::NeedsYou)
                .unwrap();
            ws.reload(cx);
        });
        trek.render(cx);
        let before: Vec<_> = [&asking]
            .into_iter()
            .chain(&quiet_ids)
            .map(|id| row_y(&trek, cx, id).expect("a row"))
            .collect();
        assert!(
            before.windows(2).all(|w| w[0] < w[1]),
            "what asks comes first: {before:?}"
        );

        // The pointer rests on the sidebar; meanwhile the question is answered elsewhere, and
        // another thread starts asking.
        let at = trek
            .bounds(cx, format!("inbox-{}", quiet_ids[0]))
            .or_else(|| trek.bounds(cx, format!("live-line-{}", quiet_ids[0])))
            .unwrap()
            .center();
        move_pointer(&trek, cx, at);
        let newcomer = quiet(&trek, cx, "Newcomer", 5_000);
        trek.update(cx, |ws, cx| {
            ws.store
                .update_thread(&asking, |t| t.run_state = RunState::Idle)
                .unwrap();
            ws.store
                .update_thread(&newcomer, |t| t.run_state = RunState::NeedsYou)
                .unwrap();
            ws.reload(cx);
        });
        trek.render(cx);
        let held: Vec<_> = [&asking]
            .into_iter()
            .chain(&quiet_ids)
            .map(|id| row_y(&trek, cx, id).expect("still a row"))
            .collect();
        assert_eq!(held, before, "no row moves under the pointer");
        assert!(
            row_y(&trek, cx, &newcomer).is_none(),
            "the newcomer waits for the pointer to leave"
        );
        assert!(
            trek.visible(cx, format!("inbox-{asking}")),
            "the answered thread stays in the Inbox, in its place"
        );

        // The pointer leaves for the transcript: the list catches up.
        move_pointer(
            &trek,
            cx,
            gpui_kit::point(gpui_kit::px(900.), gpui_kit::px(400.)),
        );
        trek.render(cx);
        let newcomer_y = row_y(&trek, cx, &newcomer).expect("the newcomer shows");
        assert!(newcomer_y <= before[0], "and comes first");
        assert!(
            row_y(&trek, cx, &asking).is_none(),
            "the answered thread, oldest of four quiet ones, folds behind Show more"
        );
    });
}

/// The Inbox's header count as last drawn, and how many of `ids` have a row in the Inbox.
fn inbox_count_and_rows(trek: &Trek, cx: &mut TestAppContext, ids: &[&String]) -> (usize, usize) {
    let sidebar = cx.read(|cx| trek.root.read(cx).sidebar.clone());
    let count = sidebar.read_with(cx, |s, _| s.inbox_count()).unwrap_or(0);
    let rows = ids
        .iter()
        .filter(|id| trek.visible(cx, format!("inbox-{id}")))
        .count();
    (count, rows)
}

#[test]
fn a_thread_that_starts_waiting_while_the_pointer_rests_on_the_sidebar_rises_to_the_inbox() {
    run(async |cx| {
        let trek = open(cx);
        // A narrow window, as in the recording that found it.
        cx.simulate_window_resize(
            trek.window,
            gpui_kit::size(gpui_kit::px(520.), gpui_kit::px(900.)),
        );
        trek.render(cx);
        let done: Vec<String> = (0..3)
            .map(|i| quiet(&trek, cx, &format!("Done {i}"), (i as i64 + 1) * 60_000))
            .collect();
        for id in &done {
            trek.update(cx, |ws, cx| {
                ws.store
                    .update_thread(id, |t| t.last_seen_at = t.updated_at - 1)
                    .unwrap();
                ws.reload(cx);
            });
        }
        let hero = quiet(&trek, cx, "Fix the checkout total", 5 * 60_000);
        trek.update(cx, |ws, cx| {
            ws.store
                .update_thread(&hero, |t| t.run_state = RunState::Working)
                .unwrap();
            ws.reload(cx);
        });
        let other = quiet(&trek, cx, "Write a tagline", 6 * 60_000);
        trek.render(cx);
        let all: Vec<&String> = done.iter().chain([&hero, &other]).collect();
        assert_eq!(inbox_count_and_rows(&trek, cx, &all), (3, 3));

        // The model menu, opened and closed again.
        trek.click(cx, "model-pill");
        trek.render(cx);
        assert!(trek.visible(cx, "mm-model"), "the menu is open");
        trek.press(cx, "escape");
        trek.render(cx);
        assert!(!trek.visible(cx, "mm-model"), "and closed");
        // Another thread opened from its row (its tab is off this narrow window's strip): the
        // pointer stays on the sidebar, where the click left it, and doesn't move again.
        trek.click(cx, format!("live-line-{other}"));
        trek.render(cx);
        assert_eq!(
            trek.read(cx, |ws, _| ws.route.clone()),
            Route::Thread(other.clone())
        );

        // The thread at work stops to ask.
        trek.update(cx, |ws, cx| {
            ws.store
                .update_thread(&hero, |t| t.run_state = RunState::NeedsYou)
                .unwrap();
            ws.reload(cx);
        });
        trek.render(cx);
        let (count, rows) = inbox_count_and_rows(&trek, cx, &all);
        assert_eq!(count, rows, "the Inbox's count is what it lists");

        // The pointer rests there: the list doesn't wait for it to leave.
        cx.executor()
            .advance_clock(std::time::Duration::from_secs(3));
        trek.render(cx);
        assert!(
            trek.visible(cx, format!("inbox-{hero}")),
            "the waiting thread is in the Inbox"
        );
        assert!(
            !trek.visible(cx, format!("live-line-{hero}")),
            "and not under Projects"
        );
        assert_eq!(inbox_count_and_rows(&trek, cx, &all), (4, 4));
    });
}

#[test]
fn a_thread_waiting_on_you_is_two_lines_high_and_says_what_it_waits_for() {
    run(async |cx| {
        let trek = open(cx);
        let plain = quiet(&trek, cx, "Plain", 60_000);
        let id = trek.send(cx, "mock:permission please");
        trek.wait_needs_you(cx, &id).await;
        trek.update(cx, |ws, cx| ws.navigate(Route::Thread(plain.clone()), cx));
        trek.render(cx);
        let (row, line) = (
            trek.bounds(cx, format!("inbox-{id}")).expect("its row"),
            trek.bounds(cx, format!("live-line-{plain}"))
                .expect("a quiet line"),
        );
        assert!(
            row.size.height > line.size.height && row.size.height < line.size.height * 2.,
            "a title and what it waits for: taller than a quiet line, but not two of them"
        );
        assert!(trek.visible(cx, format!("inbox-needs-{id}")));
        assert_eq!(
            trek.read(cx, |ws, _| ws
                .why_needs_you(&id)
                .map(|w| w.words().to_string())),
            Some("Waiting: run ./scripts/migrate.sh --apply?".to_string())
        );
    });
}

#[test]
fn a_pointer_taken_off_the_window_lets_the_held_rows_go() {
    run(async |cx| {
        let trek = open(cx);
        let quiet_ids: Vec<String> = (0..3)
            .map(|i| quiet(&trek, cx, &format!("Quiet {i}"), (i as i64 + 1) * 60_000))
            .collect();
        trek.render(cx);
        // The pointer rests on the sidebar and a thread starts asking: its row waits.
        let at = trek
            .bounds(cx, format!("inbox-{}", quiet_ids[0]))
            .or_else(|| trek.bounds(cx, format!("live-line-{}", quiet_ids[0])))
            .unwrap()
            .center();
        move_pointer(&trek, cx, at);
        let newcomer = quiet(&trek, cx, "Newcomer", 5_000);
        trek.update(cx, |ws, cx| {
            ws.store
                .update_thread(&newcomer, |t| t.run_state = RunState::NeedsYou)
                .unwrap();
            ws.reload(cx);
        });
        trek.render(cx);
        assert!(
            row_y(&trek, cx, &newcomer).is_none(),
            "the newcomer waits for the pointer to leave"
        );
        // The pointer goes off the window's edge: Windows says so with no move, and the window takes
        // GPUI's pointer off (`chrome::let_go_of_hover`), as an event off the edge would.
        trek.window(cx, |window, cx| {
            trek_app::chrome::pointer_off_window(window, cx)
        });
        cx.run_until_parked();
        trek.render(cx);
        assert!(
            row_y(&trek, cx, &newcomer).is_some(),
            "the list caught up with it"
        );
        // And the pointer is outside the window now, so the next frame doesn't move it again.
        assert!(
            !trek.window(cx, |window, _| trek_app::chrome::pointer_inside(window)),
            "moved off once, not on every frame"
        );
    });
}

/// A Study session, as `start_study` leaves it: in no project, working in the study folder.
fn study_session(trek: &Trek, cx: &mut TestAppContext, title: &str) -> String {
    trek.update(cx, |ws, cx| {
        let mut t = ws
            .store
            .create_thread(None, mock(), None, Effort::Medium, HandHolding::Auto)
            .expect("thread");
        t.title = title.into();
        t.cwd = Some(trek_core::study::dir());
        t.last_seen_at = t.updated_at;
        ws.store.save_thread(&t).expect("save");
        ws.reload(cx);
        t.id
    })
}

#[test]
fn a_study_session_is_listed_under_study_not_as_a_thread_without_a_project() {
    run(async |cx| {
        let trek = open(cx);
        let session = study_session(&trek, cx, "Learn · the chain rule");
        let loose = trek.update(cx, |ws, cx| {
            let mut t = ws
                .store
                .create_thread(None, mock(), None, Effort::Medium, HandHolding::Auto)
                .expect("thread");
            t.title = "Name ideas for the CLI".into();
            t.last_seen_at = t.updated_at;
            ws.store.save_thread(&t).unwrap();
            ws.reload(cx);
            t.id
        });
        trek.render(cx);
        assert!(trek.visible(cx, "study-sessions"), "Study has its section");
        assert!(trek.visible(cx, format!("live-line-{session}")));
        // The thread with no project keeps its group; the session isn't in it.
        assert!(trek.visible(cx, format!("live-line-{loose}")));
        assert!(trek.visible(cx, "live-proj-head-"));
        let mut under = |id: &str| {
            trek.bounds(cx, format!("live-line-{id}"))
                .map(|b| b.origin.y)
                .unwrap()
        };
        let (study_y, loose_y) = (under(&session), under(&loose));
        let study_head = trek.bounds(cx, "study-sessions").unwrap().origin.y;
        assert!(
            loose_y < study_head && study_head < study_y,
            "the session sits under Study, after the projects"
        );
        // It's one: its row is the topic, the kind at its end.
        let title = trek.read(cx, |ws, _| ws.thread(&session).unwrap().title.clone());
        assert_eq!(
            title, "Learn · the chain rule",
            "the thread keeps its title"
        );
    });
}

#[test]
fn projects_sit_under_their_own_label_after_the_inbox() {
    run(async |cx| {
        let trek = open(cx);
        let quiet_id = quiet(&trek, cx, "Quiet", 60_000);
        let working = quiet(&trek, cx, "Working", 10_000);
        let asking = quiet(&trek, cx, "Asking", 20_000);
        trek.update(cx, |ws, cx| {
            ws.store
                .update_thread(&working, |t| t.run_state = RunState::Working)
                .unwrap();
            ws.store
                .update_thread(&asking, |t| t.run_state = RunState::NeedsYou)
                .unwrap();
            ws.reload(cx);
        });
        trek.render(cx);
        let pid = project_of(&trek, cx, &quiet_id);
        let mut y = |id: String| trek.bounds(cx, id).map(|b| b.origin.y).unwrap();
        let (inbox, label, head, row) = (
            y(format!("inbox-{asking}")),
            y("section-projects".to_string()),
            y(format!("live-proj-head-{pid}")),
            y(format!("live-line-{working}")),
        );
        assert!(
            inbox < label && label < head && head < row,
            "the Inbox, the Projects label, the project, its thread at work: {inbox:?} {label:?} {head:?} {row:?}"
        );
        assert!(!trek.visible(cx, "section-active"), "no Active section");
    });
}

#[test]
fn a_paired_phone_is_a_device_that_opens_its_settings() {
    run(async |cx| {
        let trek = open(cx);
        quiet(&trek, cx, "Quiet", 60_000);
        trek.render(cx);
        assert!(!trek.visible(cx, "devices"), "no devices, no section");
        trek.update(cx, |ws, cx| {
            ws.start_test_remote();
            let remote = ws.remote.as_mut().unwrap();
            remote.devices.push(trek_remote::DeviceInfo {
                device_id: "phone".into(),
                name: "Test iPhone".into(),
                paired_at: now_ms() - 86_400_000,
                last_seen_at: None,
                app_version: None,
                platform: Some("ios".into()),
                can: vec![],
                pair_again: false,
            });
            // A machine paired the other way round isn't a phone.
            remote.devices.push(trek_remote::DeviceInfo {
                device_id: "mac".into(),
                name: "Studio Mac".into(),
                paired_at: now_ms(),
                last_seen_at: None,
                app_version: None,
                platform: Some("macos".into()),
                can: vec![],
                pair_again: false,
            });
            cx.notify();
        });
        trek.render(cx);
        assert!(trek.visible(cx, "devices"));
        assert!(trek.visible(cx, "phone-phone"));
        assert!(!trek.visible(cx, "phone-mac"));
        trek.click(cx, "phone-phone");
        trek.render(cx);
        assert_eq!(
            trek.read(cx, |ws, _| ws.route.clone()),
            Route::Settings(trek_app::workspace::SettingsPage::Mobile)
        );
    });
}

#[test]
fn a_folder_just_added_has_its_header_before_it_has_a_thread() {
    run(async |cx| {
        let trek = open(cx);
        let pid = trek.read(cx, |ws, _| {
            ws.projects
                .iter()
                .find(|p| p.path == trek.project)
                .map(|p| p.id.clone())
                .expect("the project")
        });
        trek.render(cx);
        assert!(trek.visible(cx, format!("live-proj-head-{pid}")));
        assert!(trek.visible(cx, "section-projects"));
        assert!(trek.visible(cx, "inbox-zero"), "no thread needs anything");
        // A folder only the agents' histories know of waits for a live thread.
        let known_only = trek.update(cx, |ws, cx| {
            let other = common::new_project("seen-in-history");
            let p = ws.store.ensure_project(&other).unwrap();
            ws.reload(cx);
            p.id
        });
        trek.render(cx);
        assert!(!trek.visible(cx, format!("live-proj-head-{known_only}")));
        // Removing it takes its header away.
        trek.update(cx, |ws, cx| ws.remove_project(&pid, cx));
        trek.render(cx);
        assert!(!trek.visible(cx, format!("live-proj-head-{pid}")));
    });
}

#[test]
fn an_archived_thread_is_listed_under_archived_and_comes_back_with_a_click() {
    run(async |cx| {
        let trek = open(cx);
        let id = quiet(&trek, cx, "An idea set aside", 60_000);
        trek.render(cx);
        assert!(!trek.visible(cx, "archived-toggle"), "nothing archived yet");
        trek.update(cx, |ws, cx| ws.archive(&id, cx));
        trek.render(cx);
        assert!(!trek.visible(cx, format!("line-{id}")));
        assert!(trek.visible(cx, "archived-toggle"));
        assert!(
            !trek.visible(cx, format!("archived-{id}")),
            "folded until it's opened"
        );
        trek.click(cx, "archived-toggle");
        trek.render(cx);
        assert!(trek.visible(cx, format!("archived-{id}")));
        trek.click(cx, format!("archived-{id}"));
        trek.render(cx);
        trek.read(cx, |ws, _| {
            assert!(ws.thread(&id).is_some(), "back in the lists");
            assert_eq!(ws.route, Route::Thread(id.clone()), "and open");
            assert!(ws.archived.is_empty());
        });
        assert!(!trek.visible(cx, "archived-toggle"));
    });
}

#[test]
fn a_removed_projects_threads_are_in_archived_and_bring_the_project_back() {
    run(async |cx| {
        let trek = open(cx);
        let id = quiet(&trek, cx, "Left in the removed project", 60_000);
        let pid = project_of(&trek, cx, &id);
        trek.update(cx, |ws, cx| ws.remove_project(&pid, cx));
        trek.render(cx);
        assert!(!trek.visible(cx, format!("live-proj-head-{pid}")));
        assert!(trek.read(cx, |ws, _| ws.archived.iter().any(|t| t.id == id)));
        trek.update(cx, |ws, cx| ws.restore_archived(&id, cx));
        trek.render(cx);
        assert!(trek.visible(cx, format!("live-proj-head-{pid}")));
        assert!(trek.visible(cx, format!("live-line-{id}")));
        assert!(trek.read(cx, |ws, _| {
            ws.workspace_projects().iter().any(|p| p.id == pid)
        }));
    });
}

#[test]
fn a_narrowed_list_says_so_and_the_x_lets_go_of_it() {
    run(async |cx| {
        let trek = open(cx);
        let id = quiet(&trek, cx, "In the project", 60_000);
        trek.render(cx);
        assert!(!trek.visible(cx, "filter-note"));
        // Only the chats with no project: there are none.
        trek.update(cx, |ws, cx| {
            ws.project_filter = Some(trek_app::workspace::NO_PROJECT.to_string());
            cx.notify();
        });
        trek.render(cx);
        assert!(trek.visible(cx, "filter-note"));
        assert!(trek.visible(cx, "filter-empty"));
        assert!(
            !trek.visible(cx, "inbox-zero"),
            "that isn't the inbox being empty"
        );
        assert!(!trek.visible(cx, format!("live-line-{id}")));
        trek.click(cx, "filter-clear");
        trek.render(cx);
        assert!(!trek.visible(cx, "filter-note"));
        assert!(trek.visible(cx, format!("live-line-{id}")));
    });
}

/// A project's gear menu in the project filter is drawn outside the filter: a click on one of its
/// items does what it says, where the press used to close the filter and the menu with it.
#[test]
fn the_project_filter_gear_menu_opens_project_settings() {
    run(async |cx| {
        let trek = open(cx);
        let id = quiet(&trek, cx, "Quiet", 0);
        let pid = project_of(&trek, cx, &id);
        trek.render(cx);
        trek.click(cx, "filter-projects");
        trek.click(cx, format!("pf-gear-{pid}"));
        trek.render(cx);
        // After "New thread here" and the file manager's.
        trek.window(cx, |window, cx| {
            window.within("popup-menu").click(2usize, cx)
        });
        cx.run_until_parked();
        assert!(matches!(
            trek.read(cx, |ws, _| ws.route.clone()),
            Route::Settings(trek_app::workspace::SettingsPage::Project)
        ));
        assert_eq!(
            trek.read(cx, |ws, _| ws.settings_project.clone()),
            Some(pid)
        );
    });
}

/// With one project's gear menu open, pressing another's opens that one before the first says it
/// closed: the filter still waits for the second menu's item.
#[test]
fn a_second_gear_menu_opened_over_the_first_still_works() {
    run(async |cx| {
        let trek = open(cx);
        let here = quiet(&trek, cx, "Here", 0);
        let elsewhere = trek.update(cx, |ws, cx| {
            let other = common::new_project("elsewhere");
            ws.store.ensure_project(&other).unwrap();
            // The filter lists the projects the user added.
            ws.settings.user_projects.push(other.display().to_string());
            let t = ws
                .store
                .create_thread(
                    Some(&other),
                    mock(),
                    None,
                    Effort::Medium,
                    HandHolding::Auto,
                )
                .expect("thread");
            ws.reload(cx);
            t.id
        });
        let (first, second) = (
            project_of(&trek, cx, &here),
            project_of(&trek, cx, &elsewhere),
        );
        trek.render(cx);
        trek.click(cx, "filter-projects");
        trek.click(cx, format!("pf-gear-{first}"));
        trek.render(cx);
        trek.click(cx, format!("pf-gear-{second}"));
        trek.render(cx);
        trek.window(cx, |window, cx| {
            window.within("popup-menu").click(2usize, cx)
        });
        cx.run_until_parked();
        assert_eq!(
            trek.read(cx, |ws, _| ws.settings_project.clone()),
            Some(second)
        );
    });
}

/// Hiding the sidebar with a gear menu open takes the filter away too: shown again, the sidebar
/// has no filter left waiting on a menu that's gone.
#[test]
fn the_project_filter_closes_with_the_sidebar() {
    run(async |cx| {
        let trek = open(cx);
        let id = quiet(&trek, cx, "Quiet", 0);
        let pid = project_of(&trek, cx, &id);
        trek.render(cx);
        trek.click(cx, "filter-projects");
        trek.click(cx, format!("pf-gear-{pid}"));
        trek.render(cx);
        for collapsed in [true, false] {
            trek.update(cx, |ws, cx| {
                ws.sidebar_collapsed = collapsed;
                cx.notify();
            });
            trek.render(cx);
        }
        assert!(trek.visible(cx, "filter-projects"));
        assert!(!trek.visible(cx, format!("pf-gear-{pid}")));
    });
}

#[test]
fn the_clone_dialog_takes_typing_and_says_what_an_empty_field_lacks() {
    run(async |cx| {
        let trek = open(cx);
        let ws = trek.ws.clone();
        trek.window(cx, |window, cx| {
            trek_app::clone_dialog::open(ws, window, cx)
        });
        trek.render(cx);
        assert!(trek.visible(cx, "do-clone"));
        assert!(!trek.visible(cx, "clone-error"));
        // Clone with nothing typed: the dialog stays, and says what it wants.
        trek.click(cx, "do-clone");
        trek.render(cx);
        assert!(trek.visible(cx, "do-clone"));
        assert!(trek.visible(cx, "clone-error"));
        // The cursor was in the field: typing goes there, and clears the message.
        trek.type_text(cx, " ");
        trek.render(cx);
        assert!(!trek.visible(cx, "clone-error"));
        // It says where the clone goes, and offers another folder.
        assert!(trek.visible(cx, "clone-into"));
        assert!(trek.visible(cx, "choose-clone-folder"));
        trek.click(cx, "cancel-clone");
        trek.render(cx);
        assert!(!trek.visible(cx, "do-clone"));
    });
}

#[test]
fn a_clone_goes_into_the_chosen_folder_and_the_next_one_starts_there() {
    run(async |cx| {
        let trek = open(cx);
        // One already cloned opens as it is, so nothing is fetched. Its folder is the one chosen
        // in the dialog.
        let into = trek_core::paths::data_dir().join("clones");
        std::fs::create_dir_all(into.join("atlas/.git")).unwrap();
        assert_ne!(trek.read(cx, |ws, _| ws.clone_folder()), into);
        let ws = trek.ws.clone();
        trek.window(cx, |window, cx| {
            trek_app::clone_dialog::open(ws, window, cx)
        });
        trek.render(cx);
        trek.type_text(cx, "acme/atlas");
        trek.click(cx, "choose-clone-folder");
        assert!(cx.did_prompt_for_paths());
        let picked = into.clone();
        cx.simulate_path_prompt_response(move |_| Some(vec![picked]));
        cx.run_until_parked();
        trek.render(cx);
        trek.click(cx, "do-clone");
        let added = trek.read(cx, |ws, _| ws.settings.user_projects.clone());
        assert!(added.iter().any(|p| p.ends_with("atlas")), "{added:?}");
        assert_eq!(trek.read(cx, |ws, _| ws.clone_folder()), into);
        // Remembered for the next launch.
        let kept = trek_core::settings::Settings::load().general.clone_into;
        assert_eq!(kept, Some(into.display().to_string()));
    });
}

#[test]
fn with_the_sidebar_hidden_its_toggle_says_when_something_needs_you() {
    run(async |cx| {
        let trek = open(cx);
        let asking = quiet(&trek, cx, "Asking", 60_000);
        trek.render(cx);
        assert!(!trek.visible(cx, "toggle-sidebar-needs-you"));
        set_state(&trek, cx, &asking, RunState::NeedsYou, false);
        trek.update(cx, |ws, cx| {
            ws.sidebar_collapsed = true;
            cx.notify();
        });
        trek.render(cx);
        assert!(trek.visible(cx, "toggle-sidebar-needs-you"));
        // With the sidebar showing, the Inbox says it.
        trek.update(cx, |ws, cx| {
            ws.sidebar_collapsed = false;
            cx.notify();
        });
        trek.render(cx);
        assert!(!trek.visible(cx, "toggle-sidebar-needs-you"));
        assert!(trek.visible(cx, format!("inbox-{asking}")));
    });
}

#[test]
fn the_palette_and_the_thread_menu_reach_what_the_sidebar_menu_does() {
    run(async |cx| {
        let trek = open(cx);
        let id = quiet(&trek, cx, "Pin me", 60_000);
        trek.update(cx, |ws, cx| ws.navigate(Route::Thread(id.clone()), cx));
        trek.render(cx);
        // The palette's thread commands: pin, snooze, mark unread.
        trek.press(cx, "secondary-k");
        trek.type_text(cx, "pin thread");
        trek.render(cx);
        trek.press(cx, "enter");
        assert!(trek.read(cx, |ws, _| ws.thread(&id).unwrap().pinned_at.is_some()));
        trek.press(cx, "secondary-k");
        trek.type_text(cx, "snooze thread");
        trek.render(cx);
        trek.press(cx, "enter");
        assert!(trek.read(cx, |ws, _| ws.thread(&id).unwrap().snoozed_until.is_some()));
        trek.press(cx, "secondary-k");
        trek.type_text(cx, "mark thread unread");
        trek.render(cx);
        trek.press(cx, "enter");
        assert!(trek.read(cx, |ws, _| ws.thread(&id).unwrap().is_unseen()));
    });
}

#[test]
fn a_row_whose_thread_has_a_window_of_its_own_brings_that_window_forward() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.quiet_thread(cx);
        trek.open_thread_window(cx, &id);
        trek.update(cx, |ws, cx| ws.navigate(Route::Draft { project: None }, cx));
        trek.render(cx);
        trek.click(cx, format!("live-line-{id}"));
        trek.render(cx);
        assert_eq!(
            trek.read(cx, |ws, _| ws.route.clone()),
            Route::Draft { project: None },
            "the main window stays where it was"
        );
    });
}

#[test]
fn a_snooze_can_be_undone_and_says_when_it_took_a_thread_out_of_settled() {
    run(async |cx| {
        let trek = open(cx);
        let toasts = common::toasts(&trek, cx);
        let id = quiet(&trek, cx, "Settled once", 60_000);
        trek.update(cx, |ws, cx| ws.settle(&id, cx));
        toasts.borrow_mut().clear();
        trek.update(cx, |ws, cx| ws.snooze(&id, 3, cx));
        let (message, undo) = toasts.borrow().last().cloned().expect("a toast");
        assert_eq!(message, "Snoozed for 3 h. It's out of Settled.");
        assert!(trek.read(cx, |ws, _| {
            let t = ws.thread(&id).unwrap();
            t.snoozed_until.is_some() && t.settled_at.is_none()
        }));
        trek.update(cx, |ws, cx| ws.undo(undo.expect("an Undo"), cx));
        trek.read(cx, |ws, _| {
            let t = ws.thread(&id).unwrap();
            assert!(t.snoozed_until.is_none(), "not snoozed any more");
            assert!(t.settled_at.is_some(), "settled again");
        });
        // Till morning names the time, and has its Undo too.
        trek.update(cx, |ws, cx| ws.snooze_until_morning(&id, 1, cx));
        let (message, undo) = toasts.borrow().last().cloned().expect("a toast");
        assert!(message.starts_with("Snoozed until "), "{message}");
        assert!(undo.is_some());
    });
}

#[test]
fn escape_ends_a_search_and_gives_the_keys_back() {
    run(async |cx| {
        let trek = open(cx);
        quiet(&trek, cx, "Profile the sidebar", 60_000);
        trek.render(cx);
        let sidebar = trek.root.read_with(cx, |root, _| root.sidebar.clone());
        trek.window(cx, |window, cx| {
            sidebar.update(cx, |s, cx| s.focus_search(window, cx))
        });
        trek.type_text(cx, "profile");
        assert_eq!(trek.read(cx, |ws, _| ws.search.clone()), "profile");
        trek.press(cx, "escape");
        assert_eq!(trek.read(cx, |ws, _| ws.search.clone()), "");
        // The keys are back in the composer: typing there leaves the search alone.
        trek.type_text(cx, "hello");
        assert_eq!(trek.read(cx, |ws, _| ws.search.clone()), "");
    });
}

#[test]
fn an_empty_inbox_and_an_empty_search_each_say_so() {
    run(async |cx| {
        let trek = open(cx);
        trek.render(cx);
        assert!(trek.visible(cx, "inbox-zero"));
        quiet(&trek, cx, "Profile the sidebar", 60_000);
        trek.render(cx);
        assert!(!trek.visible(cx, "inbox-zero"));
        trek.update(cx, |ws, cx| ws.set_search("zzqx nothing".into(), cx));
        trek.render(cx);
        assert!(trek.visible(cx, "search-empty"));
        trek.update(cx, |ws, cx| ws.set_search(String::new(), cx));
        trek.render(cx);
        assert!(!trek.visible(cx, "search-empty"));
    });
}

/// `id` asks for an approval, has failed, or has finished unread.
fn set_state(trek: &Trek, cx: &mut TestAppContext, id: &str, state: RunState, unread: bool) {
    trek.update(cx, |ws, cx| {
        ws.store
            .update_thread(id, |t| {
                t.run_state = state;
                if unread {
                    t.last_seen_at = t.updated_at - 1;
                }
            })
            .unwrap();
        ws.reload(cx);
    });
}

fn y(trek: &Trek, cx: &mut TestAppContext, id: String) -> gpui_kit::Pixels {
    trek.bounds(cx, id.clone())
        .unwrap_or_else(|| panic!("{id} isn't drawn"))
        .origin
        .y
}

#[test]
fn the_inbox_lists_what_needs_you_then_what_finished_and_is_gone_when_empty() {
    run(async |cx| {
        let trek = open(cx);
        let plain = quiet(&trek, cx, "Plain", 300_000);
        trek.render(cx);
        assert!(!trek.visible(cx, "inbox"), "nothing in it: no Inbox at all");

        // Newest first would put the finished one on top: what needs you comes first anyway.
        let finished = quiet(&trek, cx, "Finished", 10_000);
        let failed = quiet(&trek, cx, "Failed", 20_000);
        let asking = quiet(&trek, cx, "Asking", 30_000);
        set_state(&trek, cx, &finished, RunState::Idle, true);
        set_state(&trek, cx, &failed, RunState::Failed, false);
        set_state(&trek, cx, &asking, RunState::NeedsYou, false);
        trek.render(cx);
        assert!(trek.visible(cx, "inbox"));
        let ys = [&asking, &failed, &finished].map(|id| y(&trek, cx, format!("inbox-{id}")));
        assert!(ys.windows(2).all(|p| p[0] < p[1]), "{ys:?}");
        // Each says why in its alert's words, and where it's from.
        assert!(trek.visible(cx, format!("inbox-needs-{asking}")));
        assert!(trek.visible(cx, format!("inbox-failed-{failed}")));
        assert!(trek.visible(cx, format!("inbox-finished-{finished}")));
        for id in [&asking, &failed, &finished] {
            assert!(
                !trek.visible(cx, format!("live-line-{id}")),
                "in the Inbox, out of its project"
            );
        }
        // Above the projects.
        let pid = project_of(&trek, cx, &plain);
        assert!(ys[2] < y(&trek, cx, format!("live-proj-head-{pid}")));

        // Answered, settled and read, it's gone again.
        set_state(&trek, cx, &asking, RunState::Idle, false);
        trek.update(cx, |ws, cx| {
            ws.settle(&failed, cx);
            ws.navigate(Route::Thread(finished.clone()), cx);
        });
        trek.render(cx);
        assert!(!trek.visible(cx, "inbox"));
        assert!(trek.visible(cx, format!("live-line-{finished}")));
    });
}

#[test]
fn mark_all_read_reads_what_finished_and_leaves_what_needs_you() {
    run(async |cx| {
        let trek = open(cx);
        let done: Vec<String> = (0..2)
            .map(|i| quiet(&trek, cx, &format!("Done {i}"), (i + 1) * 60_000))
            .collect();
        let asking = quiet(&trek, cx, "Asking", 10_000);
        for id in &done {
            set_state(&trek, cx, id, RunState::Idle, true);
        }
        set_state(&trek, cx, &asking, RunState::NeedsYou, false);
        trek.render(cx);
        assert!(trek.visible(cx, "inbox-mark-read"));
        trek.click(cx, "inbox-mark-read");
        trek.render(cx);
        // What the user did here shows at once, under the pointer or not.
        for id in &done {
            assert!(!trek.read(cx, |ws, _| ws.thread(id).unwrap().is_unseen()));
            assert!(!trek.visible(cx, format!("inbox-{id}")));
            assert!(
                trek.visible(cx, format!("live-line-{id}")),
                "back in its project"
            );
        }
        assert!(
            trek.visible(cx, format!("inbox-{asking}")),
            "what needs you stays"
        );
        assert!(
            !trek.visible(cx, "inbox-mark-read"),
            "nothing left for it to read"
        );
    });
}

#[test]
fn opening_a_finished_thread_reads_it_and_sends_it_back_to_its_project() {
    run(async |cx| {
        let trek = open(cx);
        let id = quiet(&trek, cx, "Done", 60_000);
        quiet(&trek, cx, "Other", 120_000);
        set_state(&trek, cx, &id, RunState::Idle, true);
        trek.render(cx);
        let at = y(&trek, cx, format!("inbox-{id}"));
        trek.click(cx, format!("inbox-{id}"));
        trek.render(cx);
        assert_eq!(
            trek.read(cx, |ws, _| ws.route.clone()),
            Route::Thread(id.clone())
        );
        assert!(!trek.read(cx, |ws, _| ws.thread(&id).unwrap().is_unseen()));
        // Under the pointer, it holds its place.
        assert_eq!(y(&trek, cx, format!("inbox-{id}")), at);
        move_pointer(
            &trek,
            cx,
            gpui_kit::point(gpui_kit::px(900.), gpui_kit::px(400.)),
        );
        trek.render(cx);
        assert!(!trek.visible(cx, "inbox"), "the Inbox had only it");
        assert!(trek.visible(cx, format!("live-line-{id}")));
    });
}

#[test]
fn a_pinned_thread_stays_on_top_of_its_project() {
    run(async |cx| {
        let trek = open(cx);
        let ids: Vec<String> = (0..5)
            .map(|i| quiet(&trek, cx, &format!("Quiet {i}"), (i + 1) * 60_000))
            .collect();
        trek.update(cx, |ws, cx| ws.toggle_pin(&ids[4], cx));
        trek.render(cx);
        assert!(!trek.visible(cx, "section-pinned"), "no section of its own");
        assert!(
            y(&trek, cx, format!("live-line-{}", ids[4]))
                < y(&trek, cx, format!("live-line-{}", ids[0])),
            "first in its project, the oldest though it is"
        );
        // And on show past the three quiet ones.
        assert!(trek.visible(cx, format!("live-line-{}", ids[2])));
        assert!(!trek.visible(cx, format!("live-line-{}", ids[3])));
    });
}

/// "Archive finished" on a project takes its read, quiet threads and nothing else, and its Undo
/// brings them all back.
#[test]
fn archive_finished_takes_only_what_is_done_and_undo_brings_it_back() {
    use std::collections::BTreeSet;
    use trek_app::workspace::UndoAction;
    run(async |cx| {
        let trek = open(cx);
        let done: Vec<String> = (0..4)
            .map(|i| quiet(&trek, cx, &format!("Done {i}"), 60_000 * (i + 1)))
            .collect();
        let pid = project_of(&trek, cx, &done[0]);
        let mut stay: Vec<(&str, String)> = vec![];
        let mut keep = |what: &'static str, id: String| {
            stay.push((what, id.clone()));
            id
        };
        let working = keep("working", quiet(&trek, cx, "Working", 1_000));
        let asking = keep("waiting on the user", quiet(&trek, cx, "Asking", 1_000));
        let failed = keep("failed", quiet(&trek, cx, "Failed", 1_000));
        let unread = keep("unread", quiet(&trek, cx, "Unread", 1_000));
        let pinned = keep("pinned", quiet(&trek, cx, "Pinned", 1_000));
        let snoozed = keep("snoozed", quiet(&trek, cx, "Snoozed", 1_000));
        let paused = keep("paused at a limit", quiet(&trek, cx, "Paused", 1_000));
        let draft = keep("a message not sent", quiet(&trek, cx, "Draft", 1_000));
        let parent = keep("a sub-agent at work", quiet(&trek, cx, "Parent", 1_000));
        let open_now = keep("on screen", quiet(&trek, cx, "Open", 1_000));
        let never = keep("never settle", quiet(&trek, cx, "Never", 1_000));
        let handed = keep("a message handed back", quiet(&trek, cx, "Handed", 1_000));
        let pull = keep("an open pull request", quiet(&trek, cx, "Pull", 1_000));
        let checks = keep("failing checks", quiet(&trek, cx, "Checks", 1_000));
        set_state(&trek, cx, &working, RunState::Working, false);
        set_state(&trek, cx, &asking, RunState::NeedsYou, false);
        set_state(&trek, cx, &failed, RunState::Failed, false);
        set_state(&trek, cx, &unread, RunState::Idle, true);
        leave_unsent(&trek, cx, &draft, "left here");
        trek.update(cx, |ws, cx| {
            let message = trek_core::queue::Queued::new("and the tests", vec![]);
            ws.queue_put(&handed, 0, message, cx);
            assert_eq!(ws.queued(&handed), 0, "kept for when it's shown again");
        });
        open_pull_request(&trek, cx, &pull, CheckState::Pass);
        open_pull_request(&trek, cx, &checks, CheckState::Fail);
        trek.update(cx, |ws, cx| {
            let set = |id: &str, f: &dyn Fn(&mut trek_core::store::Thread)| {
                ws.store.update_thread(id, f).unwrap();
            };
            set(&pinned, &|t| t.pinned_at = Some(now_ms()));
            set(&snoozed, &|t| t.snoozed_until = Some(now_ms() + 3_600_000));
            set(&never, &|t| t.never_settle = true);
            set(&paused, &|t| {
                t.paused = Some(trek_core::limit::Pause::new(
                    "Limit reached".into(),
                    Some(now_ms() + 3_600_000),
                    Default::default(),
                    now_ms(),
                    true,
                ));
            });
            ws.reload(cx);
            assert!(ws.workers_demo(&parent, "one", cx));
            ws.navigate(Route::Thread(open_now.clone()), cx);
        });
        trek.render(cx);
        let said = toasts(&trek, cx);
        // The pointer on the project's header: the button is there, and takes them.
        let head = trek.bounds(cx, format!("live-proj-head-{pid}")).unwrap();
        assert!(!trek.visible(cx, format!("live-proj-archive-{pid}")));
        move_pointer(&trek, cx, head.center());
        trek.render(cx);
        trek.click(cx, format!("live-proj-archive-{pid}"));
        trek.render(cx);
        let archived = |cx: &TestAppContext, id: &str| {
            let stored = trek.read(cx, |ws, _| ws.store.thread(id).unwrap().unwrap());
            stored.archived_at.is_some()
        };
        for id in &done {
            assert!(archived(cx, id), "{id} is done");
        }
        for (what, id) in &stay {
            assert!(!archived(cx, id), "{what} stays");
        }
        // Nothing left to take: no button.
        assert!(!trek.visible(cx, format!("live-proj-archive-{pid}")));
        let (words, undo) = said.borrow_mut().pop().expect("a toast");
        assert_eq!(
            words,
            "Archived 4 finished threads. 2 kept: their pull requests are open"
        );
        let undo = undo.expect("an Undo");
        let UndoAction::UnarchiveAll(ids) = &undo else {
            panic!("one Undo for them all");
        };
        assert_eq!(
            ids.iter().collect::<BTreeSet<_>>(),
            done.iter().collect::<BTreeSet<_>>()
        );
        trek.update(cx, |ws, cx| ws.undo(undo, cx));
        for id in &done {
            assert!(!archived(cx, id), "{id} is back");
        }
        // One at a time, an open pull request doesn't hold a thread back. One is left to tell of.
        trek.update(cx, |ws, cx| ws.archive(&pull, cx));
        assert!(archived(cx, &pull));
        trek.update(cx, |ws, cx| ws.archive_finished(&pid, cx));
        let (words, undo) = said.borrow_mut().pop().expect("a toast");
        assert_eq!(
            words,
            "Archived 4 finished threads. 1 kept: its pull request is open"
        );
        trek.update(cx, |ws, cx| ws.undo(undo.unwrap(), cx));
        // A search shows some of them: no button that would take them all.
        trek.render(cx);
        assert!(trek.visible(cx, format!("live-proj-archive-{pid}")));
        trek.update(cx, |ws, cx| {
            ws.search = "Done".into();
            cx.notify();
        });
        trek.render(cx);
        assert!(!trek.visible(cx, format!("live-proj-archive-{pid}")));
    });
}

/// A pull request of `id`'s own, open, with one check.
fn open_pull_request(trek: &Trek, cx: &mut TestAppContext, id: &str, state: CheckState) {
    let card = Card {
        kind: Kind::Pr,
        url: Some("https://github.com/example/harbour/pull/128".into()),
        number: Some(128),
        phase: Phase::Open,
        opened: true,
        checks: vec![Check {
            name: "tests".into(),
            state,
            ..Default::default()
        }],
        ..Default::default()
    };
    trek.update(cx, |ws, cx| {
        ws.pr_checks_saw(id, "", &card, cx);
        assert!(ws.pr_checks.open_pr(id).is_some());
    });
}

/// How a thread stands is in front of its title, once, in one column for the Inbox and the
/// projects, so every title starts at the same x; the right says how long it's been at work, or
/// "Paused". Quiet, a thread's pin is there. Where it works is an icon at the right, its branch's
/// name on the card.
#[test]
fn a_rows_state_is_in_front_of_its_title_and_its_card_has_the_rest() {
    run(async |cx| {
        let trek = open(cx);
        let long = "Speed up the harbour map on phones that are a few years old";
        let pinned = quiet(&trek, cx, long, 60_000);
        let working = quiet(&trek, cx, "Working", 1_000);
        let paused = quiet(&trek, cx, "Paused", 1_000);
        let gone = quiet(&trek, cx, "Gone", 1_000);
        let asking = quiet(&trek, cx, "Asking", 1_000);
        let failed = quiet(&trek, cx, "Failed", 1_000);
        let done = quiet(&trek, cx, "Done", 1_000);
        set_state(&trek, cx, &working, RunState::Working, false);
        set_state(&trek, cx, &asking, RunState::NeedsYou, false);
        set_state(&trek, cx, &failed, RunState::Failed, false);
        set_state(&trek, cx, &done, RunState::Idle, true);
        // A worktree that's there, as its row reads it, and one that isn't.
        let tree = trek.project.join("tree");
        std::fs::create_dir_all(tree.join(".git")).unwrap();
        let worktree = |path: std::path::PathBuf| trek_core::worktree::Worktree {
            path,
            branch: "trek/map-speed".into(),
            base: "main".into(),
        };
        trek.update(cx, |ws, cx| {
            let set = |id: &str, f: &dyn Fn(&mut trek_core::store::Thread)| {
                ws.store.update_thread(id, f).unwrap();
            };
            set(&pinned, &|t| {
                t.pinned_at = Some(now_ms());
                t.worktree = Some(worktree(tree.clone()));
            });
            set(&gone, &|t| {
                t.pinned_at = Some(now_ms());
                t.worktree = Some(worktree(trek.project.join("no-such-tree")));
            });
            set(&paused, &|t| {
                t.paused = Some(trek_core::limit::Pause::new(
                    "Limit reached".into(),
                    None,
                    Default::default(),
                    now_ms(),
                    true,
                ));
            });
            ws.reload(cx);
        });
        trek.render(cx);
        // Every mark in the one column, in front.
        let marks = [
            (format!("live-line-state-{working}"), "Working"),
            (format!("inbox-state-{asking}"), "Needs you"),
            (format!("inbox-state-{failed}"), "Failed"),
            (format!("inbox-state-{done}"), "Unread"),
            (format!("live-line-pinned-{gone}"), "Pinned"),
            (format!("live-line-pinned-{pinned}"), "Pinned"),
        ];
        let column = trek.bounds(cx, marks[0].0.clone()).unwrap();
        for (id, words) in &marks {
            let at = trek.bounds(cx, id.clone()).unwrap();
            assert_eq!(at.left(), column.left(), "{id} in the column");
            let said = spoken(&trek, cx, id.clone()).unwrap_or_default();
            assert!(said.contains(words), "{id} says {said}, not {words}");
        }
        // A worktree and one that's gone: each its icon, in the one place, and what it is in words.
        let there = trek
            .bounds(cx, format!("live-line-worktree-{pinned}"))
            .unwrap();
        let missing = trek
            .bounds(cx, format!("live-line-no-folder-{gone}"))
            .unwrap();
        assert_eq!(there.left(), missing.left());
        assert_eq!(
            spoken(&trek, cx, format!("live-line-worktree-{pinned}")).as_deref(),
            Some("trek/map-speed, in a worktree off main")
        );
        assert_eq!(
            spoken(&trek, cx, format!("live-line-no-folder-{gone}")).as_deref(),
            Some("trek/map-speed: its folder is gone")
        );
        assert!(!trek.visible(cx, format!("live-line-worktree-{gone}")));
        // The right says the rest: the clock, and "Paused" with no mark for it in front.
        let clock = trek
            .bounds(cx, format!("live-line-working-{working}"))
            .unwrap();
        let pause = trek
            .bounds(cx, format!("live-line-paused-{paused}"))
            .unwrap();
        assert_eq!(clock.right(), pause.right(), "one right-hand column");
        assert!(!trek.visible(cx, format!("live-line-state-{paused}")));
        assert!(!trek.visible(cx, format!("live-line-state-{pinned}")));

        let row = trek.bounds(cx, format!("live-line-{pinned}")).unwrap();
        move_pointer(&trek, cx, row.center());
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(600));
        trek.render(cx);
        assert!(trek.visible(cx, "card-title"));
        // Its branch, then its pin.
        assert!(trek.visible(cx, ("card-fact", 1usize)));
        assert!(!trek.visible(cx, ("card-fact", 2usize)));
    });
}

/// Everything a row can say at once: at the right, before the time, its icons always in one order;
/// at the narrowest width the least telling go, and the title keeps its first letters.
#[test]
fn a_rows_icons_keep_one_order_and_give_way_to_the_title() {
    run(async |cx| {
        let trek = open(cx);
        let id = quiet(
            &trek,
            cx,
            "Speed up the harbour map on older phones",
            60_000,
        );
        let single = quiet(&trek, cx, "One helper", 60_000);
        let open_now = quiet(&trek, cx, "On screen", 1_000);
        let tree = trek.project.join("tree");
        std::fs::create_dir_all(tree.join(".git")).unwrap();
        trek.update(cx, |ws, cx| {
            ws.store
                .update_thread(&id, |t| {
                    t.pinned_at = Some(now_ms());
                    t.worktree = Some(trek_core::worktree::Worktree {
                        path: tree.clone(),
                        branch: "trek/map-speed".into(),
                        base: "main".into(),
                    });
                })
                .unwrap();
            ws.reload(cx);
            assert!(ws.workers_demo(&id, "three", cx));
            assert!(ws.workers_demo(&single, "one", cx));
        });
        leave_unsent(&trek, cx, &id, "left here");
        trek.update(cx, |ws, cx| {
            ws.navigate(Route::Thread(open_now.clone()), cx)
        });
        trek.render(cx);
        // Its loader has the front, so its pin is at the right, first of the icons.
        assert_eq!(
            spoken(&trek, cx, format!("live-line-state-{id}")).as_deref(),
            Some("Working")
        );
        let order = ["pinned", "agents", "worktree", "unsent"];
        let at: Vec<_> = (order.iter())
            .map(|what| {
                trek.bounds(cx, format!("live-line-{what}-{id}"))
                    .unwrap_or_else(|| panic!("{what} isn't drawn"))
            })
            .collect();
        for (two, what) in at.windows(2).zip(order.windows(2)) {
            assert!(two[0].right() < two[1].left(), "{what:?}: {two:?}");
        }
        let said = spoken(&trek, cx, format!("live-line-agents-{id}")).unwrap();
        assert!(said.starts_with("3 sub-agents: "), "{said}");
        let said = spoken(&trek, cx, format!("live-line-agents-{single}")).unwrap();
        assert_eq!(said, "1 sub-agent: Codex");

        pull_edge(&trek, cx, MIN_SIDEBAR_WIDTH);
        assert_eq!(sidebar_width(&trek, cx), MIN_SIDEBAR_WIDTH);
        assert!(!trek.visible(cx, format!("live-line-pinned-{id}")));
        assert!(
            trek.visible(cx, format!("live-line-unsent-{id}")),
            "a message not sent never goes"
        );
        // The title has what's between the state column and the first icon left.
        let mark = trek.bounds(cx, format!("live-line-state-{id}")).unwrap();
        let first = (order.iter())
            .filter_map(|what| trek.bounds(cx, format!("live-line-{what}-{id}")))
            .map(|at| at.left())
            .reduce(|a, b| a.min(b))
            .unwrap();
        let title = first - mark.right() - px(10.);
        assert!(title >= px(80.), "room for about twelve letters: {title:?}");
        assert!(
            trek.visible(cx, format!("live-line-agents-{single}")),
            "a row with room keeps its icons"
        );
    });
}

#[test]
fn counts_times_and_devices_end_on_one_right_hand_column() {
    run(async |cx| {
        let trek = open(cx);
        let read = quiet(&trek, cx, "Read", 60_000);
        let working = quiet(&trek, cx, "Working", 20_000);
        let asking = quiet(&trek, cx, "Asking", 30_000);
        let done = quiet(&trek, cx, "Done", 40_000);
        let settled = quiet(&trek, cx, "Settled", 90_000);
        set_state(&trek, cx, &working, RunState::Working, false);
        set_state(&trek, cx, &asking, RunState::NeedsYou, false);
        set_state(&trek, cx, &done, RunState::Idle, true);
        trek.update(cx, |ws, cx| {
            ws.settle(&settled, cx);
            ws.settled_open = true;
            ws.start_test_remote();
            let remote = ws.remote.as_mut().unwrap();
            remote.devices.push(trek_remote::DeviceInfo {
                device_id: "phone".into(),
                name: "Test iPhone".into(),
                paired_at: now_ms() - 86_400_000,
                last_seen_at: Some(now_ms() - 120_000),
                app_version: None,
                platform: Some("ios".into()),
                can: vec![],
                pair_again: false,
            });
            cx.notify();
        });
        trek.render(cx);
        let pid = project_of(&trek, cx, &read);
        // An open project shows its + where its count would be, not the count (below).
        let column: Vec<(String, f32)> = [
            format!("live-line-time-{read}"),
            format!("live-line-working-{working}"),
            format!("inbox-time-{asking}"),
            "inbox-mark-read".to_string(),
            "phone-seen-phone".to_string(),
            "settled-count".to_string(),
            format!("settled-proj-count-{pid}"),
            format!("line-time-{settled}"),
        ]
        .into_iter()
        .map(|id| {
            let right = trek
                .bounds(cx, id.clone())
                .unwrap_or_else(|| panic!("{id} isn't drawn"))
                .right()
                .as_f32();
            (id, right)
        })
        .collect();
        let edge = column[0].1;
        for (id, right) in &column {
            assert!(
                (right - edge).abs() < 0.5,
                "{id} ends at {right}, the column at {edge}: {column:?}"
            );
        }
        // On a project's header, "New thread here" is there: nothing moves for the pointer.
        let head = trek.bounds(cx, format!("live-proj-head-{pid}")).unwrap();
        move_pointer(&trek, cx, head.center());
        trek.render(cx);
        assert!(trek.visible(cx, format!("live-proj-new-{pid}")));
        let right = trek
            .bounds(cx, format!("live-line-time-{read}"))
            .unwrap()
            .right()
            .as_f32();
        assert!((right - edge).abs() < 0.5);
        // Folded, the project's count ends on the column too, and the + lies over it on hover.
        trek.click(cx, format!("live-fold-{pid}"));
        move_pointer(&trek, cx, point(px(900.), px(400.)));
        trek.render(cx);
        let count = trek
            .bounds(cx, format!("live-proj-count-{pid}"))
            .expect("a folded project's count")
            .right()
            .as_f32();
        assert!((count - edge).abs() < 0.5, "{count} against {edge}");
        let head = trek.bounds(cx, format!("live-proj-head-{pid}")).unwrap();
        move_pointer(&trek, cx, head.center());
        trek.render(cx);
        assert!(trek.visible(cx, format!("live-proj-new-{pid}")));
        assert!(!trek.visible(cx, format!("live-proj-count-{pid}")));
    });
}

// ---------- the sidebar's width ----------

use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{point, px};
use trek_core::settings::{
    DEFAULT_SIDEBAR_WIDTH, MAX_SIDEBAR_WIDTH, MIN_SIDEBAR_WIDTH, SIDEBAR_SNAP_WIDTH,
};

fn sidebar_width(trek: &Trek, cx: &mut TestAppContext) -> f32 {
    trek.bounds(cx, "sidebar")
        .map(|b| b.size.width.as_f32())
        .unwrap_or(0.)
}

fn saved_width() -> f32 {
    trek_core::settings::Settings::load().layout.sidebar_width
}

/// Press the sidebar's edge and pull it to `x`, as the pointer would.
fn pull_edge(trek: &Trek, cx: &mut TestAppContext, x: f32) {
    let at = trek.bounds(cx, "sidebar-resize").expect("edge").center();
    trek.window(cx, |window, cx| {
        window.drag(at, point(px(x), at.y), cx);
    });
    trek.render(cx);
    cx.run_until_parked();
    trek.render(cx);
}

#[test]
fn the_sidebars_edge_drags_its_width_within_a_range_and_remembers_it() {
    run(async |cx| {
        let trek = open(cx);
        assert_eq!(sidebar_width(&trek, cx), DEFAULT_SIDEBAR_WIDTH);
        // Narrower and wider, live.
        pull_edge(&trek, cx, 240.);
        assert!(
            (sidebar_width(&trek, cx) - 240.).abs() < 2.,
            "{}",
            sidebar_width(&trek, cx)
        );
        pull_edge(&trek, cx, 360.);
        assert!((sidebar_width(&trek, cx) - 360.).abs() < 2.);
        // Held inside its range at both ends.
        pull_edge(&trek, cx, 5000.);
        assert_eq!(sidebar_width(&trek, cx), MAX_SIDEBAR_WIDTH);
        pull_edge(&trek, cx, MIN_SIDEBAR_WIDTH - 20.);
        assert_eq!(sidebar_width(&trek, cx), MIN_SIDEBAR_WIDTH);
        assert!(trek.read(cx, |ws, _| !ws.sidebar_collapsed));
        // The title bar's cluster ends where the sidebar does (the mode switch follows it).
        let side = trek.bounds(cx, "sidebar").unwrap();
        let switch = trek.bounds(cx, "mode-switch").unwrap().origin.x;
        assert!(
            (switch - (side.size.width + px(8.))).abs() <= px(1.),
            "{switch:?}"
        );
        // Kept for the next launch, and the native views are back after the drag.
        assert_eq!(saved_width(), MIN_SIDEBAR_WIDTH);
        assert!(trek.read(cx, |ws, _| !ws.overlay_open && !ws.sidebar_dragging));
    });
}

#[test]
fn pulled_narrower_than_the_snap_the_sidebar_folds_and_the_toggle_brings_back_its_width() {
    run(async |cx| {
        let trek = open(cx);
        pull_edge(&trek, cx, 330.);
        let good = sidebar_width(&trek, cx);
        assert!((good - 330.).abs() < 2.);
        // Past the snap: folded, as the toggle leaves it, with the width it had before the drag.
        pull_edge(&trek, cx, SIDEBAR_SNAP_WIDTH - 40.);
        assert!(trek.read(cx, |ws, _| ws.sidebar_collapsed));
        assert!(!trek.visible(cx, "sidebar"));
        assert!((saved_width() - good).abs() < 2., "{}", saved_width());
        // The same toggle (⌘B) shows it again, at that width.
        trek.press(cx, "secondary-b");
        trek.render(cx);
        cx.run_until_parked();
        trek.render(cx);
        assert!(trek.read(cx, |ws, _| !ws.sidebar_collapsed));
        assert!((sidebar_width(&trek, cx) - good).abs() < 2.);
    });
}

#[test]
fn dragging_out_from_the_folded_edge_opens_it_and_a_double_click_resets_the_width() {
    run(async |cx| {
        let trek = open(cx);
        trek.update(cx, |ws, cx| {
            ws.settings.layout.sidebar_width = 400.;
            ws.sidebar_collapsed = true;
            cx.notify();
        });
        trek.render(cx);
        cx.run_until_parked();
        trek.render(cx);
        assert!(!trek.visible(cx, "sidebar"));
        // A short pull stays folded; a longer one opens it where the pointer is.
        let at = trek
            .bounds(cx, "sidebar-resize")
            .expect("folded edge")
            .center();
        trek.window(cx, |window, cx| window.drag(at, point(px(60.), at.y), cx));
        trek.render(cx);
        assert!(trek.read(cx, |ws, _| ws.sidebar_collapsed));
        trek.window(cx, |window, cx| window.drag(at, point(px(300.), at.y), cx));
        trek.render(cx);
        cx.run_until_parked();
        trek.render(cx);
        assert!(trek.read(cx, |ws, _| !ws.sidebar_collapsed));
        let width = sidebar_width(&trek, cx);
        assert!((width - 300.).abs() < 12., "{width}");
        // Double-click: Trek's own width.
        trek.window(cx, |window, cx| window.double_click("sidebar-resize", cx));
        trek.render(cx);
        assert_eq!(sidebar_width(&trek, cx), DEFAULT_SIDEBAR_WIDTH);
        assert_eq!(saved_width(), DEFAULT_SIDEBAR_WIDTH);
    });
}

#[test]
fn a_saved_width_is_what_a_new_window_opens_with_and_a_small_window_holds_it_back() {
    run(async |cx| {
        let trek = open_with(cx, |s| s.layout.sidebar_width = 420.);
        assert_eq!(sidebar_width(&trek, cx), 420.);
        // A window that can't give the chat its room gives the sidebar less than it was left at.
        cx.simulate_window_resize(trek.window, gpui_kit::size(px(800.), px(700.)));
        trek.render(cx);
        let held = sidebar_width(&trek, cx);
        assert!((MIN_SIDEBAR_WIDTH..420.).contains(&held), "{held}");
        // Not a width the file is changed to.
        assert_eq!(
            trek.read(cx, |ws, _| ws.settings.layout.sidebar_width),
            420.
        );
    });
}

// ---------- the tools panel's width ----------

fn panel_width(trek: &Trek, cx: &mut TestAppContext) -> f32 {
    trek.bounds(cx, "tools-out")
        .map(|b| b.size.width.as_f32())
        .unwrap_or(0.)
}

/// Press the tools panel's edge and pull it to `x`, as the pointer would.
fn pull_panel_edge(trek: &Trek, cx: &mut TestAppContext, x: f32) {
    let at = trek.bounds(cx, "panel-resize").expect("edge").center();
    trek.window(cx, |window, cx| window.drag(at, point(px(x), at.y), cx));
    trek.render(cx);
    cx.run_until_parked();
    trek.render(cx);
}

#[test]
fn the_tools_panels_edge_drags_both_ways_and_a_double_click_resets_it() {
    use trek_app::panels::MIN_PANEL;
    use trek_core::settings::DEFAULT_RIGHT_PANEL_WIDTH;
    run(async |cx| {
        let trek = open(cx);
        cx.simulate_window_resize(trek.window, gpui_kit::size(px(1600.), px(900.)));
        trek.press(cx, "secondary-j");
        trek.render(cx);
        cx.run_until_parked();
        trek.render(cx);
        let start = panel_width(&trek, cx);
        assert_eq!(start, DEFAULT_RIGHT_PANEL_WIDTH);
        let edge = trek.bounds(cx, "panel-resize").unwrap().center().x.as_f32();
        // Pulled left: wider.
        pull_panel_edge(&trek, cx, edge - 100.);
        let wider = panel_width(&trek, cx);
        assert!((wider - (start + 100.)).abs() < 2., "{wider}");
        // Pushed right, over the panel itself: narrower (it did nothing before).
        let edge = trek.bounds(cx, "panel-resize").unwrap().center().x.as_f32();
        pull_panel_edge(&trek, cx, edge + 160.);
        let narrower = panel_width(&trek, cx);
        assert!((narrower - (wider - 160.)).abs() < 2., "{narrower}");
        // All the way right: held at the minimum, and kept for the next launch.
        pull_panel_edge(&trek, cx, 5000.);
        assert_eq!(panel_width(&trek, cx), MIN_PANEL);
        assert_eq!(
            trek_core::settings::Settings::load()
                .layout
                .right_panel_width,
            MIN_PANEL
        );
        assert!(trek.read(cx, |ws, _| !ws.overlay_open));
        // Double-click: the default width again.
        trek.window(cx, |window, cx| window.double_click("panel-resize", cx));
        trek.render(cx);
        assert_eq!(panel_width(&trek, cx), DEFAULT_RIGHT_PANEL_WIDTH);
    });
}
