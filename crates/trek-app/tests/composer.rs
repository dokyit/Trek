//! The main window's composer: drafts kept per thread, delivery keys, the pills it shows.

mod common;

use common::*;
use trek_app::workspace::{Route, WorkspaceEvent};

/// What's typed stays with the thread (or new-thread draft) it was typed for: moving to another
/// thread shows that thread's own draft, and coming back brings the text back.
#[test]
fn drafts_stay_with_their_thread() {
    run(async |cx| {
        let trek = open(cx);
        let project = trek.project.clone();
        trek.type_text(cx, "for the new thread");
        let a = trek.quiet_thread(cx);
        assert_eq!(
            trek.composer_text(cx),
            "",
            "a thread doesn't show the new thread's draft"
        );
        trek.type_text(cx, "for A");
        let b = trek.quiet_thread(cx);
        assert_eq!(trek.composer_text(cx), "", "B doesn't show A's draft");
        trek.update(cx, |ws, cx| ws.navigate(Route::Thread(a.clone()), cx));
        assert_eq!(trek.composer_text(cx), "for A");
        trek.update(cx, |ws, cx| {
            ws.navigate(
                Route::Draft {
                    project: Some(project),
                },
                cx,
            )
        });
        assert_eq!(trek.composer_text(cx), "for the new thread");
        trek.update(cx, |ws, cx| ws.navigate(Route::Thread(b), cx));
        assert_eq!(trek.composer_text(cx), "");
    });
}

/// A new thread's project chip goes by the name the user gave the project, not its folder's.
#[test]
fn the_project_chip_shows_a_renamed_project_s_name() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.update(cx, |ws, cx| {
            let id = ws.store.ensure_project(&trek.project).unwrap().id;
            ws.reload(cx);
            id
        });
        let mut width_as = |name: &str| {
            trek.update(cx, |ws, cx| ws.rename_project(&id, name, cx));
            trek.render(cx);
            trek.bounds(cx, "project-picker").unwrap().size.width
        };
        let (short, long) = (width_as("ab"), width_as("a longer name"));
        assert!(short < long, "{short:?} {long:?}");
    });
}

/// Undo takes back what was typed for a thread across a visit to another.
#[test]
fn undo_takes_back_what_was_typed_before_a_thread_switch() {
    run(async |cx| {
        let trek = open(cx);
        let a = trek.quiet_thread(cx);
        trek.type_text(cx, "for A");
        let b = trek.quiet_thread(cx);
        trek.type_text(cx, "for B");
        trek.update(cx, |ws, cx| ws.navigate(Route::Thread(a), cx));
        assert_eq!(trek.composer_text(cx), "for A");
        trek.press(cx, "secondary-z");
        assert_eq!(trek.composer_text(cx), "");
        trek.update(cx, |ws, cx| ws.navigate(Route::Thread(b), cx));
        trek.press(cx, "secondary-z");
        assert_eq!(trek.composer_text(cx), "", "B keeps its own history");
    });
}

#[test]
fn leaving_an_empty_draft_discards_its_history() {
    run(async |cx| {
        let trek = open(cx);
        let a = trek.quiet_thread(cx);
        trek.type_text(cx, "discard me");
        trek.press(cx, "secondary-a");
        trek.press(cx, "backspace");
        assert_eq!(trek.composer_text(cx), "");
        trek.press(cx, "secondary-z");
        assert_eq!(trek.composer_text(cx), "discard me");
        trek.press(
            cx,
            if cfg!(target_os = "macos") {
                "cmd-shift-z"
            } else {
                "ctrl-y"
            },
        );
        assert_eq!(trek.composer_text(cx), "");
        trek.quiet_thread(cx);
        trek.update(cx, |ws, cx| ws.navigate(Route::Thread(a), cx));
        trek.press(cx, "secondary-z");
        assert_eq!(trek.composer_text(cx), "");
    });
}

/// A message a rewind puts back lands in its own thread's composer and doesn't follow the user
/// to another thread.
#[test]
fn a_message_put_back_stays_in_its_thread() {
    run(async |cx| {
        let trek = open(cx);
        let a = trek.quiet_thread(cx);
        let b = trek.quiet_thread(cx);
        // Navigating and handing the message over in one go, as a fork does.
        trek.update(cx, |ws, cx| {
            ws.navigate(Route::Thread(a.clone()), cx);
            cx.emit(WorkspaceEvent::ComposeIn {
                scope: trek_app::workspace::Scope::Main,
                thread: a.clone(),
                text: "How does the app start up?".into(),
                images: vec![],
                edit: None,
            });
        });
        assert_eq!(trek.composer_text(cx), "How does the app start up?");
        trek.update(cx, |ws, cx| ws.navigate(Route::Thread(b), cx));
        assert_eq!(trek.composer_text(cx), "", "the message stays with A");
        trek.update(cx, |ws, cx| ws.navigate(Route::Thread(a), cx));
        assert_eq!(trek.composer_text(cx), "How does the app start up?");
    });
}

/// While a turn runs, ↩ goes the way Settings › General says (steer, by default) and ⌥↩ the
/// other way: here, queued for after the turn.
#[test]
fn option_return_sends_the_other_way_mid_turn() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.send(cx, "mock:long 30s");
        let tid = id.clone();
        trek.wait(cx, "the turn to start", move |ws| {
            ws.live
                .get(&tid)
                .is_some_and(|l| l.turn_started.is_some() && l.commands.is_some())
        })
        .await;
        trek.type_text(cx, "and then this");
        trek.press(cx, "alt-enter");
        assert_eq!(
            trek.read(cx, |ws, _| ws.queued(&id)),
            1,
            "queued behind the running turn"
        );
        assert_eq!(trek.composer_text(cx), "");
        trek.update(cx, |ws, cx| ws.interrupt(&id, cx));
    });
}

/// The send button says which keys do what, mid-turn too.
#[test]
fn the_send_hint_names_the_keys() {
    use trek_app::composer::delivery_hint;
    use trek_core::settings::FollowUp;
    trek_app::keys::with_mac(true, || {
        assert_eq!(
            delivery_hint(false, FollowUp::Steer, false),
            "Send ↩ · New line ⇧↩"
        );
        assert_eq!(
            delivery_hint(true, FollowUp::Steer, false),
            "Send ⌘↩ · New line ↩"
        );
        assert_eq!(
            delivery_hint(false, FollowUp::Steer, true),
            "↩ steers the running turn · ⌥↩ queues for after it"
        );
        assert_eq!(
            delivery_hint(false, FollowUp::Queue, true),
            "↩ queues for after the turn · ⌥↩ steers it now"
        );
    });
    trek_app::keys::with_mac(false, || {
        assert_eq!(
            delivery_hint(false, FollowUp::Steer, false),
            "Send Enter · New line Shift+Enter"
        );
        assert_eq!(
            delivery_hint(true, FollowUp::Steer, false),
            "Send Ctrl+Enter · New line Enter"
        );
        assert_eq!(
            delivery_hint(false, FollowUp::Steer, true),
            "Enter steers the running turn · Alt+Enter queues for after it"
        );
        assert_eq!(
            delivery_hint(false, FollowUp::Queue, true),
            "Enter queues for after the turn · Alt+Enter steers it now"
        );
    });
}

/// The context ring stays out of the way early in a thread and shows once there's something to
/// watch. The Plan pill is in a thread's composer as on a new thread's.
#[test]
fn the_context_ring_waits_and_plan_is_always_there() {
    run(async |cx| {
        let trek = open(cx);
        assert!(trek.visible(cx, "plan-pill"), "on a new thread");
        let id = trek.quiet_thread(cx);
        trek.render(cx);
        assert!(trek.visible(cx, "plan-pill"), "in a thread under way");
        let set = |trek: &Trek, cx: &mut gpui_kit::TestAppContext, used: u64| {
            let id = id.clone();
            trek.update(cx, move |ws, cx| {
                ws.live.entry(id).or_default().context = Some((used, 200_000));
                cx.notify();
            });
            trek.render(cx);
        };
        set(&trek, cx, 20_000);
        assert!(!trek.visible(cx, "context-ring"), "10% isn't worth a ring");
        set(&trek, cx, 100_000);
        assert!(trek.visible(cx, "context-ring"), "50% is");
    });
}

/// The agent's last context report outlasts its session: a thread not run since launch shows
/// what the store kept of it.
#[test]
fn a_threads_last_context_shows_before_its_agent_runs() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.send(cx, "mock:say Done.");
        trek.wait_done(cx, &id, trek_core::RunState::Idle).await;
        let (live, kept) = trek.read(cx, |ws, _| {
            (
                ws.live.get(&id).and_then(|l| l.context),
                ws.store.context(&id).unwrap(),
            )
        });
        assert!(live.is_some_and(|(used, _)| used > 0));
        assert_eq!(kept, live, "each report is kept");

        let quiet = trek.update(cx, |ws, _| {
            let t = (ws.store)
                .create_thread(
                    Some(&trek.project),
                    mock(),
                    None,
                    trek_core::Effort::Medium,
                    trek_core::HandHolding::Auto,
                )
                .expect("thread");
            ws.store.set_context(&t.id, 100_000, 200_000).unwrap();
            t.id
        });
        trek.update(cx, |ws, cx| {
            ws.reload(cx);
            ws.navigate(Route::Thread(quiet.clone()), cx);
        });
        cx.run_until_parked();
        trek.render(cx);
        assert_eq!(
            trek.read(cx, |ws, _| ws.live.get(&quiet).and_then(|l| l.context)),
            Some((100_000, 200_000))
        );
        assert!(trek.visible(cx, "context-ring"));
    });
}

/// After a toast offering an undo, there's time to reach it.
#[test]
fn undo_toasts_stay_long_enough_to_reach() {
    use std::time::Duration;
    use trek_app::root::toast_lifetime;
    assert!(toast_lifetime("Settled", true) >= Duration::from_secs(10));
    assert_eq!(toast_lifetime("Settled", false), Duration::from_secs(5));
    let long = "Titles are written with Claude Code, which isn't available. Used the first message instead.";
    assert!(
        toast_lifetime(long, false) > Duration::from_secs(5),
        "a long one stays longer"
    );
    assert!(toast_lifetime(&long.repeat(10), false) <= Duration::from_secs(12));
}

/// ⌘E settles the thread on screen and says which, with an undo.
#[test]
fn command_e_settles_with_an_undo() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.quiet_thread(cx);
        trek.update(cx, |ws, cx| ws.rename(&id, "Add a note".into(), cx));
        let seen = std::rc::Rc::new(std::cell::RefCell::new(vec![]));
        let sink = seen.clone();
        cx.update(|cx| {
            cx.subscribe(&trek.ws, move |_, event: &WorkspaceEvent, _| {
                if let WorkspaceEvent::Toast { message, undo } = event {
                    sink.borrow_mut().push((message.clone(), undo.is_some()));
                }
            })
            .detach()
        });
        // Trek in front, so the toast has a window to show in.
        cx.update(|cx| trek_app::root::init(trek.ws.clone(), cx));
        trek.window(cx, |window, _| window.activate_window());
        cx.run_until_parked();
        trek.press(cx, "secondary-e");
        assert!(trek.read(cx, |ws, _| {
            ws.thread(&id).is_some_and(|t| t.settled_at.is_some())
        }));
        assert_eq!(*seen.borrow(), [("Settled “Add a note”".to_string(), true)]);
        // The toast is on screen, with its Undo.
        assert_eq!(
            trek.window(cx, |window, cx| trek_app::toast::count(window, cx)),
            1
        );
        std::thread::sleep(std::time::Duration::from_millis(450));
        trek.render(cx);
        trek.click(cx, "undo");
        assert!(
            trek.read(cx, |ws, _| ws
                .thread(&id)
                .is_some_and(|t| t.settled_at.is_none())),
            "Undo brings it back"
        );
        // Another one, left alone: it goes once its time is up.
        trek.update(cx, |ws, cx| ws.settle(&id, cx));
        assert!(trek.window(cx, |window, cx| trek_app::toast::count(window, cx)) >= 1);
        cx.executor()
            .advance_clock(std::time::Duration::from_secs(12));
        cx.run_until_parked();
        std::thread::sleep(std::time::Duration::from_millis(300));
        cx.executor()
            .advance_clock(std::time::Duration::from_secs(1));
        cx.run_until_parked();
        assert_eq!(
            trek.window(cx, |window, cx| trek_app::toast::count(window, cx)),
            0,
            "gone after its time"
        );
    });
}

/// A window too narrow for the sidebar, the chat and the tools panel: the sidebar steps aside
/// (at the smallest window the chat and panel then fit side by side); past that the panel floats.
#[test]
fn a_narrow_window_makes_room_for_the_tools_panel() {
    use trek_app::root::{SIDEBAR_WIDTH, overlay_panel, sidebar_yields};
    assert!(!sidebar_yields(1280., SIDEBAR_WIDTH, true, false));
    assert!(sidebar_yields(760., SIDEBAR_WIDTH, true, false));
    assert!(
        !sidebar_yields(760., SIDEBAR_WIDTH, false, false),
        "only for the panel"
    );
    assert!(
        !sidebar_yields(760., SIDEBAR_WIDTH, true, true),
        "settings have no panel"
    );
    assert!(
        !overlay_panel(760. - 8. - 16.),
        "the smallest window fits chat and panel once the sidebar steps aside"
    );
    assert!(overlay_panel(760. - SIDEBAR_WIDTH - 16.));
}

/// OpenCode 2's effort levels are each model's own. Once a session says which its model offers,
/// the effort menu shows those, and a thread on a level the model doesn't have moves to the one
/// the session is on (the model's default); a level it has stays.
#[test]
fn a_models_own_efforts_replace_the_shared_ones() {
    use trek_agents::{AcpInfo, AgentEvent};
    use trek_core::catalog::ModelInfo;
    use trek_core::{AgentId, Effort, HandHolding};
    run(async |cx| {
        let trek = open(cx);
        let shared = vec![Effort::Low, Effort::Medium, Effort::High];
        let id = trek.update(cx, |ws, cx| {
            let model = |id: &str| ModelInfo {
                id: id.into(),
                name: id.into(),
                efforts: shared.clone(),
                tier: 0,
                fast: None,
                context: None,
                caps: None,
                about: None,
                older: false,
            };
            ws.acp_info.insert(
                "opencode".into(),
                Ok(AcpInfo {
                    models: vec![model("opencode/a"), model("opencode/b")],
                    ..Default::default()
                }),
            );
            let t = ws
                .store
                .create_thread(
                    Some(&trek.project),
                    AgentId::OpenCode,
                    Some("opencode/b".into()),
                    Effort::Low,
                    HandHolding::Auto,
                )
                .unwrap();
            ws.reload(cx);
            ws.navigate(Route::Thread(t.id.clone()), cx);
            t.id
        });
        let said = |effort| AgentEvent::Efforts {
            model: "opencode/b".into(),
            efforts: vec![Effort::Medium, Effort::High],
            effort,
        };
        trek.update(cx, |ws, cx| {
            ws.apply_events(&id, vec![said(Some(Effort::Medium))], cx)
        });
        assert_eq!(
            trek.read(cx, |ws, _| ws.thread(&id).unwrap().effort),
            Effort::Medium,
            "B has no Low: its default"
        );
        let efforts = |cx: &mut gpui_kit::TestAppContext, m: &str| {
            trek.read(cx, |ws, _| {
                ws.models_for(&AgentId::OpenCode)
                    .into_iter()
                    .find(|i| i.id == m)
                    .unwrap()
                    .efforts
            })
        };
        assert_eq!(
            efforts(cx, "opencode/b"),
            vec![Effort::Medium, Effort::High]
        );
        assert_eq!(
            efforts(cx, "opencode/a"),
            shared,
            "another model's are as they were"
        );
        trek.render(cx);
        trek.click(cx, "model-pill");
        trek.render(cx);
        trek.click(cx, "mm-effort");
        trek.render(cx);
        assert!(
            trek.visible(cx, "eff-medium")
                && trek.visible(cx, "eff-high")
                && !trek.visible(cx, "eff-low")
        );
        // Picked from those, it stays whatever level the session reports next.
        trek.click(cx, "eff-high");
        trek.update(cx, |ws, cx| {
            ws.apply_events(&id, vec![said(Some(Effort::Medium))], cx)
        });
        assert_eq!(
            trek.read(cx, |ws, _| ws.thread(&id).unwrap().effort),
            Effort::High
        );
    });
}

#[test]
fn the_model_picker_calls_its_rail_an_agent_not_a_provider() {
    run(async |cx| {
        let trek = open(cx);
        trek.render(cx);
        trek.click(cx, "model-pill");
        trek.render(cx);
        trek.click(cx, "mm-model");
        trek.render(cx);
        assert!(trek.visible(cx, "model-source"));
    });
}

#[test]
fn a_first_message_whose_thread_couldnt_be_made_goes_back_to_the_composer() {
    run(async |cx| {
        let trek = open(cx);
        trek.update(cx, |ws, cx| ws.navigate(Route::Draft { project: None }, cx));
        trek.render(cx);
        // No folder can be made for a thread in no project: a file has the place they go.
        let chats = trek_core::paths::chats_dir();
        let _ = std::fs::remove_dir_all(&chats);
        std::fs::create_dir_all(chats.parent().unwrap()).unwrap();
        std::fs::write(&chats, "").unwrap();
        let image = trek.project.join("shot.png");
        image::RgbaImage::from_pixel(4, 4, image::Rgba([90, 140, 200, 255]))
            .save(&image)
            .unwrap();
        let composer = cx.read(|cx| trek.root.read(cx).composer.clone());
        composer.update(cx, |c, cx| c.attach_image(image.clone(), cx));
        trek.type_text(cx, "a long prompt");
        trek.press(cx, "enter");
        assert_eq!(
            trek.read(cx, |ws, _| ws.route.clone()),
            Route::Draft { project: None },
            "no thread"
        );
        assert_eq!(trek.composer_text(cx), "a long prompt");
        assert_eq!(cx.read(|cx| composer.read(cx).attached().0), [image]);
        std::fs::remove_file(&chats).unwrap();
    });
}

/// The picker's trigger is only recomputed as text changes. Enter with the caret moved out of
/// the token must not replace what lies between the caret and the old `@`.
#[test]
fn a_pick_with_the_caret_gone_from_the_token_replaces_nothing() {
    run(async |cx| {
        let trek = open(cx);
        std::fs::write(trek.project.join("alpha_only.rs"), "").unwrap();
        let picks = |trek: &Trek, cx: &gpui_kit::TestAppContext| {
            cx.read(|cx| trek.root.read(cx).composer.read(cx).picks(cx))
        };
        trek.type_text(cx, "fix the bug in @alpha");
        for _ in 0..2000 {
            cx.run_until_parked();
            if picks(&trek, cx).contains(&"alpha_only.rs".to_string()) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(
            picks(&trek, cx).contains(&"alpha_only.rs".to_string()),
            "{:?}",
            picks(&trek, cx)
        );
        trek.press(cx, "home");
        trek.press(cx, "enter");
        assert_eq!(trek.composer_text(cx), "fix the bug in @alpha");
        assert!(
            picks(&trek, cx).is_empty(),
            "the picker closed with the caret out of the token"
        );
    });
}

/// In a paragraph the prompt wraps, Home and End go to the ends of the line shown, a second press
/// on to the paragraph's; Up on the first line goes to the start and sets the column there, so
/// Down lands at the start of the next line, not back where Up began.
#[test]
fn home_end_and_the_arrows_follow_the_lines_shown() {
    run(async |cx| {
        let trek = open(cx);
        let said = "the quick brown fox jumps over the lazy dog ".repeat(12);
        let said = said.trim_end();
        trek.type_text(cx, said);
        trek.render(cx);
        let caret = |trek: &Trek, cx: &gpui_kit::TestAppContext| trek.composer_caret(cx);
        assert_eq!(caret(&trek, cx), said.len());

        trek.press(cx, "home");
        let last_line = caret(&trek, cx);
        assert!(0 < last_line && last_line < said.len(), "{last_line}");
        trek.press(cx, "home");
        assert_eq!(caret(&trek, cx), 0, "a second Home: the paragraph's start");

        trek.press(cx, "end");
        let first_line = caret(&trek, cx);
        assert!(0 < first_line && first_line < said.len(), "{first_line}");
        trek.press(cx, "end");
        assert_eq!(
            caret(&trek, cx),
            said.len(),
            "a second End: the paragraph's end"
        );

        trek.press(cx, "home");
        trek.press(cx, "home");
        assert_eq!(caret(&trek, cx), 0);
        for _ in 0..5 {
            trek.press(cx, "right");
        }
        trek.press(cx, "up");
        assert_eq!(caret(&trek, cx), 0);
        trek.press(cx, "down");
        let second_line = caret(&trek, cx);
        assert!(second_line > 5, "{second_line}");
        // From the start of a line shown, Home goes on to the paragraph's; from inside it, it
        // would stop at the line's.
        trek.press(cx, "home");
        assert_eq!(
            caret(&trek, cx),
            0,
            "Down landed at {second_line}, not at the start of the line"
        );

        // The end of a line shown is the same offset as the start of the next: Down keeps the
        // column of the end, where the caret is drawn.
        trek.press(cx, "end");
        assert_eq!(caret(&trek, cx), first_line);
        trek.press(cx, "down");
        let below_the_end = caret(&trek, cx);
        assert!(
            below_the_end > first_line + first_line / 2,
            "Down from the end of the line, at {first_line}, landed at {below_the_end}"
        );
    });
}

/// A picker with no rows has nothing for Enter to pick: `echo $HOME` or `thanks @bob` sends.
#[test]
fn enter_sends_when_the_picker_has_no_rows() {
    run(async |cx| {
        let trek = open(cx);
        trek.type_text(cx, "mock:hi $nosuchskill_zz");
        let picks = cx.read(|cx| trek.root.read(cx).composer.read(cx).picks(cx));
        assert!(picks.is_empty(), "{picks:?}");
        trek.press(cx, "enter");
        assert!(
            matches!(trek.read(cx, |ws, _| ws.route.clone()), Route::Thread(_)),
            "the message was sent"
        );
    });
}

/// "Run a command /" in the + menu keeps the draft: the slash goes in front of it.
#[test]
fn the_command_item_keeps_the_draft() {
    run(async |cx| {
        let trek = open(cx);
        let composer = cx.read(|cx| trek.root.read(cx).composer.clone());
        let open_commands = |trek: &Trek, cx: &mut gpui_kit::TestAppContext| {
            trek.window(cx, |window, cx| {
                composer.update(cx, |c, cx| {
                    trek_app::composer::pickers::insert_trigger(c, "/", window, cx)
                })
            })
        };
        trek.type_text(cx, "a long prompt");
        open_commands(&trek, cx);
        assert_eq!(trek.composer_text(cx), "/a long prompt");
        trek.press(cx, "escape");
        assert_eq!(trek.composer_text(cx), "/a long prompt");
    });
}

/// `@` completes files the agent made after the index was first built.
#[test]
fn the_file_picker_sees_files_made_since_it_first_looked() {
    run(async |cx| {
        let trek = open(cx);
        let picks = |trek: &Trek, cx: &gpui_kit::TestAppContext| {
            cx.read(|cx| trek.root.read(cx).composer.read(cx).picks(cx))
        };
        std::fs::write(trek.project.join("first_file.rs"), "").unwrap();
        trek.type_text(cx, "@first_f");
        for _ in 0..2000 {
            cx.run_until_parked();
            if picks(&trek, cx).contains(&"first_file.rs".to_string()) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(picks(&trek, cx).contains(&"first_file.rs".to_string()));
        std::fs::write(trek.project.join("later_file.rs"), "").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(2100));
        trek.press(cx, "escape");
        trek.type_text(cx, " @later_f");
        for _ in 0..2000 {
            cx.run_until_parked();
            if picks(&trek, cx).contains(&"later_file.rs".to_string()) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(
            picks(&trek, cx).contains(&"later_file.rs".to_string()),
            "{:?}",
            picks(&trek, cx)
        );
    });
}

/// Files picked or dropped that aren't images (a PDF, a video) go on the strip as tiles, not into
/// the text; as the message goes they're mentioned after it as `@path` (in quotes when the path
/// has a space), which is what the agent, the transcript and the queue get.
#[test]
fn picked_files_are_tiles_and_go_after_the_message_as_mentions() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.quiet_thread(cx);
        let composer = cx.read(|cx| trek.root.read(cx).composer.clone());
        let (pdf, clip) = files(&trek, ["Quarterly Report.pdf", "clip.mov"]);
        trek.type_text(cx, "please review");
        composer.update(cx, |c, cx| c.add_files(&[pdf.clone(), clip.clone()], cx));
        assert_eq!(trek.composer_text(cx), "please review");
        assert_eq!(tiles(&trek, cx), [pdf.clone(), clip.clone()]);
        // The caret stays where it was.
        trek.type_text(cx, " thanks");
        let want = format!(
            "please review thanks @\"{}\" @{} ",
            pdf.display(),
            clip.display()
        );
        assert_eq!(cx.read(|cx| composer.read(cx).written_text(cx)), want);
        trek.press(cx, "enter");
        assert_eq!(trek.composer_text(cx), "");
        assert!(tiles(&trek, cx).is_empty());
        let sent = trek.item_ix(
            cx,
            &id,
            |i| matches!(i, trek_core::store::Item::User { text, .. } if text.trim() == want.trim()),
        );
        // The transcript shows the PDF as a chip under the message (the video plays there).
        trek.thread_view(cx).update(cx, |v, cx| v.scroll_to_top(cx));
        trek.render(cx);
        assert!(trek.visible(cx, ("user-file", sent * 100)));
        assert!(!trek.visible(cx, ("user-file", sent * 100 + 1)));
    });
}

/// A tile's × takes the file off; a file only once.
#[test]
fn a_tile_comes_off_with_its_x() {
    run(async |cx| {
        let trek = open(cx);
        let composer = cx.read(|cx| trek.root.read(cx).composer.clone());
        let (pdf, clip) = files(&trek, ["a.pdf", "b.mp4"]);
        composer.update(cx, |c, cx| {
            c.add_files(&[pdf.clone(), clip.clone(), pdf.clone()], cx)
        });
        assert_eq!(tiles(&trek, cx), [pdf.clone(), clip.clone()]);
        trek.window(cx, |window, cx| {
            gpui_kit::test::TestWindowExt::hover(window, ("attachment-file", 0usize), cx)
        });
        trek.click(cx, ("att-file-x", 0usize));
        assert_eq!(tiles(&trek, cx), [clip]);
    });
}

/// Tiles stay with the thread they were added in, as typed text does, and come back with it.
#[test]
fn tiles_stay_with_their_thread() {
    run(async |cx| {
        let trek = open(cx);
        let composer = cx.read(|cx| trek.root.read(cx).composer.clone());
        let (pdf, _) = files(&trek, ["spec.pdf", "unused.txt"]);
        let a = trek.quiet_thread(cx);
        trek.type_text(cx, "for A");
        composer.update(cx, |c, cx| c.add_files(std::slice::from_ref(&pdf), cx));
        trek.quiet_thread(cx);
        assert_eq!(trek.composer_text(cx), "");
        assert!(tiles(&trek, cx).is_empty());
        trek.update(cx, |ws, cx| ws.navigate(Route::Thread(a), cx));
        assert_eq!(trek.composer_text(cx), "for A");
        assert_eq!(tiles(&trek, cx), [pdf]);
    });
}

/// A message that comes back (a rewind, a follow-up that never went out, an edit) has its files
/// back as tiles, and its words in the prompt.
#[test]
fn a_message_put_back_has_its_files_as_tiles() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.quiet_thread(cx);
        let composer = cx.read(|cx| trek.root.read(cx).composer.clone());
        let (pdf, clip) = files(&trek, ["Q3 report.pdf", "demo.mov"]);
        let sent = format!("look at these @\"{}\" @{} ", pdf.display(), clip.display());
        trek.window(cx, |window, cx| {
            composer.update(cx, |c, cx| c.restore(&sent, &[], window, cx))
        });
        assert_eq!(trek.composer_text(cx), "look at these");
        assert_eq!(tiles(&trek, cx), [pdf.clone(), clip.clone()]);
        assert_eq!(cx.read(|cx| composer.read(cx).written_text(cx)), sent);
        // Editing a sent message: the same, and cancelling brings back what was there.
        trek.window(cx, |window, cx| {
            composer.update(cx, |c, cx| {
                c.compose(&id, "again", &[], Some("u1".into()), window, cx)
            })
        });
        assert_eq!(trek.composer_text(cx), "again");
        assert!(tiles(&trek, cx).is_empty());
        trek.press(cx, "escape");
        assert_eq!(trek.composer_text(cx), "look at these");
        assert_eq!(tiles(&trek, cx), [pdf, clip]);
    });
}

/// Voice mode, driven without a mic: the take opens as `ask_to_dictate` opens it once both
/// permissions are in, and `heard` stands in for the recognizer.
fn open_voice(
    trek: &Trek,
    cx: &mut gpui_kit::TestAppContext,
    live: bool,
) -> async_channel::Sender<trek_app::dictate::Heard> {
    let composer = cx.read(|cx| trek.root.read(cx).composer.clone());
    let (heard, results) = async_channel::unbounded();
    trek.window(cx, |window, cx| {
        composer.update(cx, |c, cx| c.begin_voice(live, results, window, cx))
    });
    trek.render(cx);
    heard
}

fn voice_preview(trek: &Trek, cx: &gpui_kit::TestAppContext) -> (String, std::ops::Range<usize>) {
    cx.read(|cx| trek.root.read(cx).composer.read(cx).voice_preview_text())
}

fn voice_phase(trek: &Trek, cx: &gpui_kit::TestAppContext) -> trek_app::composer::voice::Phase {
    cx.read(|cx| trek.root.read(cx).composer.read(cx).voice_phase())
}

/// What the recognizer hears shows at the caret, styled as interim and revised in place, but
/// the message itself holds only what was typed: a draft put away mid-take keeps no unconfirmed
/// words, and the take ends there.
#[test]
fn interim_dictation_never_lands_in_the_draft() {
    use trek_app::composer::voice::Phase;
    use trek_app::dictate::Heard;
    run(async |cx| {
        let trek = open(cx);
        let project = trek.project.clone();
        trek.type_text(cx, "Please");
        let heard = open_voice(&trek, cx, true);
        assert!(
            trek.visible(cx, "voice-row")
                && trek.visible(cx, "voice-confirm")
                && trek.visible(cx, "voice-cancel")
        );
        assert!(
            !trek.visible(cx, "send"),
            "the waveform row replaces the toolbar"
        );
        heard.try_send(Heard::Partial("it is can".into())).unwrap();
        trek.render(cx);
        assert_eq!(
            voice_preview(&trek, cx),
            ("Please it is can".to_string(), 7..16)
        );
        heard
            .try_send(Heard::Partial("it is. Can you make the button".into()))
            .unwrap();
        trek.render(cx);
        let (text, interim) = voice_preview(&trek, cx);
        assert_eq!(
            &text[interim], "it is. Can you make the button",
            "revised in place"
        );
        assert_eq!(
            trek.composer_text(cx),
            "Please",
            "interim text is not in the message"
        );
        // Another thread on screen: the draft goes away as typed and the take ends.
        trek.quiet_thread(cx);
        assert_eq!(voice_phase(&trek, cx), Phase::Idle);
        assert_eq!(trek.composer_text(cx), "");
        trek.update(cx, |ws, cx| {
            ws.navigate(
                Route::Draft {
                    project: Some(project),
                },
                cx,
            )
        });
        assert_eq!(
            trek.composer_text(cx),
            "Please",
            "the draft holds no unconfirmed words"
        );
        // A result arriving after the take ended changes nothing.
        let _ = heard.try_send(Heard::Final("late".into()));
        trek.render(cx);
        assert_eq!(trek.composer_text(cx), "Please");
    });
}

/// ✓ (and ↩) puts the text in as typed: the recognizer's final text when it settles in time,
/// else what was on screen once the grace runs out. The toolbar comes back with the caret
/// after the words.
#[test]
fn confirming_dictation_commits_the_text() {
    use trek_app::composer::voice::{GRACE, Phase};
    use trek_app::dictate::Heard;
    run(async |cx| {
        let trek = open(cx);
        trek.type_text(cx, "Note:");
        let heard = open_voice(&trek, cx, true);
        heard
            .try_send(Heard::Partial("make the buttons bigger".into()))
            .unwrap();
        trek.render(cx);
        trek.click(cx, "voice-confirm");
        assert_eq!(voice_phase(&trek, cx), Phase::Finishing);
        assert_eq!(
            trek.composer_text(cx),
            "Note:",
            "nothing goes in until it settles"
        );
        heard
            .try_send(Heard::Final(
                "make the buttons bigger, but keep the padding.".into(),
            ))
            .unwrap();
        trek.render(cx);
        assert_eq!(voice_phase(&trek, cx), Phase::Idle);
        assert_eq!(
            trek.composer_text(cx),
            "Note: Make the buttons bigger, but keep the padding."
        );
        assert!(
            trek.visible(cx, "send") && !trek.visible(cx, "voice-row"),
            "the toolbar is back"
        );
        trek.type_text(cx, " Thanks");
        assert_eq!(
            trek.composer_text(cx),
            "Note: Make the buttons bigger, but keep the padding. Thanks",
            "the caret is after the words"
        );

        // ↩, and a recognizer that doesn't settle: the shown text goes in after the grace.
        trek.update(cx, |ws, cx| ws.navigate(Route::Draft { project: None }, cx));
        let heard = open_voice(&trek, cx, true);
        heard.try_send(Heard::Partial("all right".into())).unwrap();
        trek.render(cx);
        trek.press(cx, "enter");
        assert_eq!(voice_phase(&trek, cx), Phase::Finishing);
        cx.executor().advance_clock(GRACE);
        trek.render(cx);
        assert_eq!(trek.composer_text(cx), "All right");
        assert_eq!(voice_phase(&trek, cx), Phase::Idle);
    });
}

/// ✕ (and esc) drops what was heard: the message is as it was, caret included.
#[test]
fn cancelling_dictation_restores_the_message() {
    use trek_app::composer::voice::Phase;
    use trek_app::dictate::Heard;
    run(async |cx| {
        let trek = open(cx);
        trek.type_text(cx, "keep this");
        let heard = open_voice(&trek, cx, true);
        heard
            .try_send(Heard::Partial("noise noise".into()))
            .unwrap();
        trek.render(cx);
        trek.click(cx, "voice-cancel");
        assert_eq!(voice_phase(&trek, cx), Phase::Idle);
        assert_eq!(trek.composer_text(cx), "keep this");
        assert!(trek.visible(cx, "send"));
        let heard = open_voice(&trek, cx, true);
        heard.try_send(Heard::Partial("more noise".into())).unwrap();
        trek.render(cx);
        trek.press(cx, "escape");
        assert_eq!(voice_phase(&trek, cx), Phase::Idle);
        assert_eq!(trek.composer_text(cx), "keep this");
        trek.type_text(cx, "!");
        assert_eq!(
            trek.composer_text(cx),
            "keep this!",
            "focus and caret are back in the message"
        );
    });
}

/// The waveform's levels: silence stays a row of dots, a sound rises within a tick and falls
/// back over a few, readings out of range are held to 0 to 1, the newest is last, and the
/// history is capped. Meter readings map from dBFS.
#[test]
fn waveform_levels_rise_fast_and_fall_slowly() {
    use trek_app::composer::voice::{KEPT, Levels};
    use trek_app::dictate::{loudness, loudness_db};
    let mut levels = Levels::default();
    for _ in 0..5 {
        levels.push(0.);
    }
    assert!(levels.bars().all(|b| b == 0.), "silence is dots");
    levels.push(1.);
    let peak = levels.bars().last().unwrap();
    assert!(peak >= 0.65, "a burst shows at once: {peak}");
    levels.push(0.);
    let after = levels.bars().last().unwrap();
    assert!(
        after > 0.3 && after < peak,
        "and falls back gradually: {after}"
    );
    for _ in 0..30 {
        levels.push(0.);
    }
    assert_eq!(levels.bars().last(), Some(0.), "back to a dot");
    levels.push(f32::NAN);
    levels.push(7.);
    assert!(levels.bars().all(|b| (0. ..=1.).contains(&b)));
    for _ in 0..KEPT + 50 {
        levels.push(0.5);
    }
    assert_eq!(levels.bars().len(), KEPT, "the history is capped");
    // A quiet voice, an ordinary one and a loud one look it, and a fan is the room, not speech.
    let peak = |room: f32, voice: f32| {
        let mut l = Levels::default();
        for i in 0..200 {
            l.push(if i % 10 < 5 { voice } else { room });
        }
        l.bars().rev().take(20).fold(0., f32::max)
    };
    let (soft, usual, loud) = (peak(0.05, 0.3), peak(0.05, 0.5), peak(0.05, 0.85));
    assert!(soft > 0.3 && soft < 0.5, "{soft}");
    assert!(usual > soft + 0.15 && usual < loud - 0.15, "{usual}");
    assert!(loud > 0.85, "{loud}");
    let mut fan = Levels::default();
    for _ in 0..600 {
        fan.push(0.3);
    }
    let last = fan.bars().last().unwrap();
    assert!(last < 0.15, "a steady hum settles to dots: {last}");
    assert_eq!(loudness_db(-160.), 0.);
    assert_eq!(loudness_db(0.), 1.);
    assert_eq!(loudness_db(f32::NEG_INFINITY), 0.);
    assert!(
        loudness_db(-30.) > 0.3 && loudness_db(-30.) < 0.7,
        "speech sits mid-strip"
    );
    assert_eq!(loudness(&[]), 0.);
    assert_eq!(loudness(&[0.; 64]), 0.);
    assert!(loudness(&[0.5, -0.5, 0.5, -0.5]) > 0.9);
}

/// The toolbar row's state machine: mic → asking → listening → ✓ finishing → idle, with ✕,
/// failures, backgrounding and the file fallback each ending it their own way.
#[test]
fn the_voice_toolbar_moves_through_its_states() {
    use trek_app::composer::voice::{Effect, Event, Phase, Voice};
    let started = |live| Event::Started {
        live,
        value: "Hi".into(),
        cursor: 2,
    };
    let mut v = Voice::default();
    assert!(!v.active());
    assert_eq!(
        v.step(Event::Mic),
        Effect {
            ask: true,
            ..Default::default()
        }
    );
    assert_eq!((v.phase, v.take), (Phase::Asking, 1));
    assert!(!v.active(), "the toolbar stays while macOS asks");
    assert_eq!(
        v.step(Event::Background),
        Effect::default(),
        "a permission dialog takes focus: ignored"
    );
    assert_eq!(
        v.step(Event::Mic),
        Effect::default(),
        "the spinning mic does nothing"
    );
    v.step(started(true));
    assert!(v.active() && v.phase == Phase::Listening);
    v.step(Event::Partial("there".into()));
    assert_eq!(v.preview(), ("Hi there".to_string(), 3..8));
    assert_eq!(
        v.step(Event::Confirm),
        Effect {
            finish: true,
            ..Default::default()
        }
    );
    assert_eq!(v.phase, Phase::Finishing);
    assert_eq!(v.step(Event::Confirm), Effect::default(), "✓ once");
    assert_eq!(
        v.step(Event::Background),
        Effect::default(),
        "settling goes on in the background"
    );
    v.step(Event::Partial("there you".into()));
    assert_eq!(
        v.step(Event::GraceOver),
        Effect {
            end: true,
            commit: Some("There you".into()),
            heard: Some("there you".into()),
            ..Default::default()
        }
    );
    assert_eq!(v.phase, Phase::Idle);
    assert_eq!(
        v.step(Event::Final("late".into())),
        Effect::default(),
        "a result after the take ends is ignored"
    );

    // Refused: back to the toolbar with why.
    v.step(Event::Mic);
    assert_eq!(
        v.step(Event::Failed("no mic".into())),
        Effect {
            end: true,
            toast: Some("no mic".into()),
            ..Default::default()
        }
    );
    assert_eq!(v.take, 2);

    // ✕ drops the words; the mic while listening is ✓.
    v.step(Event::Mic);
    v.step(started(true));
    v.step(Event::Partial("scratch that".into()));
    assert_eq!(
        v.step(Event::Cancel),
        Effect {
            end: true,
            ..Default::default()
        }
    );
    v.step(Event::Mic);
    v.step(started(true));
    assert_eq!(
        v.step(Event::Mic),
        Effect {
            finish: true,
            ..Default::default()
        }
    );
    assert_eq!(
        v.step(Event::Final("  ".into())),
        Effect {
            end: true,
            toast: Some(trek_i18n::said!("composer-dictation-nothing")),
            ..Default::default()
        }
    );

    // Backgrounded or failing mid-take: what was heard stays, with a toast.
    v.step(Event::Mic);
    v.step(started(true));
    v.step(Event::Partial("half a thought".into()));
    let e = v.step(Event::Background);
    assert_eq!((e.end, e.commit.as_deref()), (true, Some("Half a thought")));
    assert!(e.toast.is_some_and(|t| t.contains("background")));
    v.step(Event::Mic);
    v.step(started(true));
    let e = v.step(Event::Failed("the mic went away".into()));
    assert_eq!((e.end, e.commit), (true, None));
    assert_eq!(
        e.toast.as_deref(),
        Some("Dictation stopped: the mic went away")
    );

    // After ✓, a failure keeps what was shown, quietly.
    v.step(Event::Mic);
    v.step(started(true));
    v.step(Event::Partial("ship it".into()));
    v.step(Event::Confirm);
    assert_eq!(
        v.step(Event::Failed("No speech detected".into())),
        Effect {
            end: true,
            commit: Some("Ship it".into()),
            heard: Some("ship it".into()),
            ..Default::default()
        }
    );

    // The recorded-file fallback: no partials, and ✓ waits for Speech however long it takes.
    v.step(Event::Mic);
    v.step(started(false));
    v.step(Event::Confirm);
    assert_eq!(
        v.step(Event::GraceOver),
        Effect::default(),
        "no grace for a file being transcribed"
    );
    assert_eq!(
        v.step(Event::Final("from the file".into())),
        Effect {
            end: true,
            commit: Some("From the file.".into()),
            heard: Some("from the file".into()),
            ..Default::default()
        }
    );

    // Getting ready (a speech model downloading): the row shows how far it's got; ✓ isn't there
    // to press, the download goes on in the background, ✕ gives it up, a failure says why, and
    // the take opens from it as from asking.
    let mut v = Voice::default();
    v.step(Event::Mic);
    let third = trek_app::dictate::Progress {
        done: 47 << 20,
        total: 141 << 20,
    };
    assert_eq!(v.step(Event::Preparing(third)), Effect::default());
    assert_eq!(v.phase, Phase::Preparing);
    assert!(v.row() && !v.active(), "the row, over the text as typed");
    assert_eq!(
        v.preparing().as_deref(),
        Some("Getting dictation ready: 47 of 141 MB")
    );
    assert_eq!(v.step(Event::Mic), Effect::default());
    assert_eq!(v.step(Event::Confirm), Effect::default());
    assert_eq!(v.step(Event::Background), Effect::default());
    assert_eq!(
        v.step(Event::Cancel),
        Effect {
            end: true,
            abandon: true,
            ..Default::default()
        }
    );
    assert!(v.phase == Phase::Idle && !v.row() && v.preparing().is_none());
    v.step(Event::Mic);
    v.step(Event::Preparing(third));
    assert_eq!(
        v.step(Event::Failed("offline".into())),
        Effect {
            end: true,
            toast: Some("offline".into()),
            ..Default::default()
        }
    );
    v.step(Event::Mic);
    v.step(Event::Preparing(third));
    v.step(started(true));
    assert!(v.active() && v.progress.is_none());
    assert_eq!(
        v.step(Event::Preparing(third)),
        Effect::default(),
        "late progress changes nothing"
    );
    assert_eq!(v.phase, Phase::Listening);

    // A model to say yes to first (Linux): the row asks, ✕ says no and nothing was started, the
    // button (and only that) agrees and asks anew, and an answer to the first ask is stale.
    let mut v = Voice::default();
    v.step(Event::Mic);
    assert_eq!(v.step(Event::Offer(147_951_465)), Effect::default());
    assert!(v.phase == Phase::Offering && v.row() && !v.active());
    let (says, button) = v.offering().expect("what it asks");
    assert!(says.starts_with("Dictation needs a speech model on this "));
    assert_eq!(button, "Download 141 MB");
    assert_eq!(v.step(Event::Background), Effect::default(), "it waits");
    assert_eq!(
        v.step(Event::Cancel),
        Effect {
            end: true,
            ..Default::default()
        },
        "nothing to abandon"
    );
    assert!(v.phase == Phase::Idle && v.offering().is_none());
    v.step(Event::Mic);
    v.step(Event::Offer(147_951_465));
    let first = v.take;
    assert_eq!(v.step(Event::Mic), Effect::default(), "not a yes");
    assert_eq!(v.phase, Phase::Offering);
    assert_eq!(
        v.step(Event::Confirm),
        Effect {
            agree: true,
            ask: true,
            ..Default::default()
        }
    );
    assert!(v.phase == Phase::Asking && v.take > first);

    // The preview splices at the caret with a space either side as needed, on a char boundary.
    let mut v = Voice::default();
    v.step(Event::Started {
        live: true,
        value: "héllo world".into(),
        cursor: 2,
    });
    assert_eq!(
        v.preview(),
        ("héllo world".to_string(), 1..1),
        "nothing heard yet: no interim range"
    );
    let mut v = Voice::default();
    v.step(Event::Started {
        live: true,
        value: "ab".into(),
        cursor: 1,
    });
    v.step(Event::Partial(" the ".into()));
    assert_eq!(v.preview(), ("a the b".to_string(), 2..5));
}

/// Every toast's message, in order.
fn said(
    toasts: &std::rc::Rc<
        std::cell::RefCell<Vec<(String, Option<trek_app::workspace::UndoAction>)>>,
    >,
) -> Vec<String> {
    toasts.borrow().iter().map(|(m, _)| m.clone()).collect()
}

/// Where Trek can dictate (a fake recognizer standing in), the mic opens a take: it asks, the
/// waveform comes up once the take listens, what's heard shows as it's revised, and ✓ stops the
/// mic and puts the take's text in as typed. Nothing holds the mic after.
#[test]
fn the_mic_opens_a_take_and_puts_in_what_it_heard() {
    use trek_app::composer::voice::Phase;
    use trek_app::dictate::{Heard, fake};
    run(async |cx| {
        let dictation = fake::install();
        let trek = open(cx);
        assert!(trek.visible(cx, "dictate"), "the mic is there");
        trek.type_text(cx, "Note:");
        trek.click(cx, "dictate");
        assert_eq!(dictation.asked(), 1);
        assert_eq!(voice_phase(&trek, cx), Phase::Listening);
        assert!(dictation.listening());
        trek.render(cx);
        assert!(trek.visible(cx, "voice-row") && !trek.visible(cx, "dictate"));

        dictation.hear(Heard::Partial("make the buttons".into()));
        trek.render(cx);
        assert_eq!(
            voice_preview(&trek, cx),
            ("Note: Make the buttons".to_string(), 6..22)
        );
        dictation.hear(Heard::Partial("make the buttons bigger".into()));
        trek.render(cx);
        assert_eq!(voice_preview(&trek, cx).0, "Note: Make the buttons bigger");
        assert_eq!(trek.composer_text(cx), "Note:", "nothing typed until ✓");

        trek.click(cx, "voice-confirm");
        assert!(
            dictation.finished() && !dictation.listening(),
            "✓ stops the mic"
        );
        assert_eq!(voice_phase(&trek, cx), Phase::Finishing);
        dictation.hear(Heard::Final("Make the buttons bigger.".into()));
        trek.render(cx);
        assert_eq!(voice_phase(&trek, cx), Phase::Idle);
        assert_eq!(trek.composer_text(cx), "Note: Make the buttons bigger.");
        assert!(
            !dictation.mic_open(),
            "the take is over: nothing holds the mic"
        );
        assert!(trek.visible(cx, "dictate") && !trek.visible(cx, "voice-row"));

        // A second take starts afresh, and a take that ends on its own (silence) puts its words
        // in too.
        trek.click(cx, "dictate");
        assert_eq!(dictation.takes(), 2);
        dictation.hear(Heard::Partial("thanks".into()));
        dictation.hear(Heard::Final("Thanks.".into()));
        trek.render(cx);
        assert_eq!(
            trek.composer_text(cx),
            "Note: Make the buttons bigger. Thanks."
        );
        assert!(!dictation.mic_open());
    });
}

/// A long take with pauses, as macOS's Speech reports it (each pause closes a segment and the
/// results after it hold only the new one's words; the last result only the last segment),
/// through the Mac backend's segments: what shows is every sentence so far, and ✓ puts all three
/// in after what was typed. ✕ on a second take like it drops the whole take.
#[test]
fn a_long_take_keeps_every_sentence_across_pauses() {
    use trek_app::dictate::segments::{Kind, Segments};
    use trek_app::dictate::{Heard, fake};
    let speech = [
        (Kind::Partial, "The first thing"),
        (Kind::Partial, "The first thing I want is a button"),
        (Kind::Segment, "The first thing I want is a button."),
        (Kind::Partial, "Then the second"),
        (Kind::Segment, "Then the second part lists the files."),
        (Kind::Partial, "And finally"),
        (Kind::Partial, "And finally a summary"),
    ];
    let all = "The first thing I want is a button. Then the second part lists the files. And \
               finally, a summary at the end.";
    run(async |cx| {
        let dictation = fake::install();
        let trek = open(cx);
        trek.type_text(cx, "Note:");
        trek.click(cx, "dictate");
        let mut take = Segments::default();
        for (kind, text) in speech {
            dictation.hear(take.result(kind, text, true).heard);
        }
        trek.render(cx);
        assert_eq!(
            voice_preview(&trek, cx).0,
            "Note: The first thing I want is a button. Then the second part lists the files. And \
             finally a summary"
        );
        trek.click(cx, "voice-confirm");
        let last = take.result(Kind::Done, "And finally, a summary at the end.", false);
        assert_eq!(last.heard, Heard::Final(all.into()));
        dictation.hear(last.heard);
        trek.render(cx);
        assert_eq!(trek.composer_text(cx), format!("Note: {all}"));

        trek.click(cx, "dictate");
        let mut take = Segments::default();
        for (kind, text) in speech {
            dictation.hear(take.result(kind, text, true).heard);
        }
        trek.render(cx);
        trek.click(cx, "voice-cancel");
        trek.render(cx);
        assert_eq!(
            trek.composer_text(cx),
            format!("Note: {all}"),
            "✕ drops the whole take"
        );
        assert!(!dictation.mic_open());
    });
}

/// What goes in is what was said as it would be written, and undo brings the words back as they
/// were heard, then takes them out.
#[test]
fn undo_brings_back_the_words_as_they_were_heard() {
    use trek_app::dictate::{Heard, fake};
    run(async |cx| {
        let dictation = fake::install();
        let trek = open(cx);
        trek.type_text(cx, "Note:");
        trek.click(cx, "dictate");
        let heard = "Um, make it red. Scratch that. Make it blue.";
        dictation.hear(Heard::Partial(heard.into()));
        trek.render(cx);
        assert_eq!(voice_preview(&trek, cx).0, "Note: Make it blue.");
        trek.click(cx, "voice-confirm");
        dictation.hear(Heard::Final(heard.into()));
        trek.render(cx);
        assert_eq!(trek.composer_text(cx), "Note: Make it blue.");
        trek.press(cx, "secondary-z");
        assert_eq!(trek.composer_text(cx), format!("Note: {heard}"));
        trek.press(cx, "secondary-z");
        assert_eq!(trek.composer_text(cx), "Note:");
    });
}

/// `text` as Apple's recognizers are heard, each `|` a pause of 0.7 s.
fn paused(text: &str) -> trek_app::dictate::said::Said {
    let mut said = trek_app::dictate::said::Said::default();
    let mut pauses = Vec::new();
    for (i, part) in text.split(" | ").enumerate() {
        if i > 0 {
            said.text.push(' ');
            pauses.push((said.text.len(), 0.7));
        }
        said.text.push_str(part);
    }
    said.pauses = Some(pauses);
    said
}

/// Say `text` with the mic's own button and be quiet: a take that asks to be sent ends by itself.
fn say(
    trek: &Trek,
    cx: &mut gpui_kit::TestAppContext,
    dictation: &trek_app::dictate::fake::Fake,
    text: &str,
) {
    use trek_app::composer::voice::{Phase, TICK};
    use trek_app::dictate::Heard;
    let quiet = |cx: &mut gpui_kit::TestAppContext| {
        for _ in 0..40 {
            cx.executor().advance_clock(TICK);
            cx.run_until_parked();
        }
    };
    trek.click(cx, "dictate");
    dictation.hear(Heard::Partial(paused(text)));
    trek.render(cx);
    // Still talking: nothing happens.
    dictation.set_level(0.8);
    quiet(cx);
    assert_eq!(voice_phase(trek, cx), Phase::Listening);
    dictation.set_level(0.);
    quiet(cx);
}

/// The user's messages in a thread.
fn sent(trek: &Trek, cx: &gpui_kit::TestAppContext, id: &str) -> Vec<String> {
    trek.items(cx, id)
        .into_iter()
        .filter_map(|i| match i {
            trek_core::store::Item::User { text, .. } => Some(text),
            _ => None,
        })
        .collect()
}

/// "Send it" after a finished sentence and a pause sends the message to the thread it was said
/// in: the take ends once it's quiet, the text goes in, and it's sent after a wait in which esc,
/// typing, or a click in the text keeps it.
#[test]
fn send_it_sends_after_a_wait_that_can_be_stopped() {
    use trek_app::composer::voice::{Phase, SENDING};
    use trek_app::dictate::{Heard, fake};
    run(async |cx| {
        let dictation = fake::install();
        let trek = open(cx);
        in_front(&trek, cx);
        let id = trek.quiet_thread(cx);
        let ask = |cx: &mut gpui_kit::TestAppContext| {
            say(&trek, cx, &dictation, "Fix the test. | Send it.");
            assert_eq!(voice_preview(&trek, cx).0, "Fix the test.");
            assert_eq!(
                voice_phase(&trek, cx),
                Phase::Finishing,
                "it ends by itself"
            );
            dictation.hear(Heard::Final(paused("Fix the test. | Send it.")));
            trek.render(cx);
            assert_eq!(voice_phase(&trek, cx), Phase::Sending);
            assert_eq!(trek.composer_text(cx), "Fix the test.");
            assert!(!dictation.mic_open());
        };
        let empty = |cx: &mut gpui_kit::TestAppContext| {
            for _ in 0..8 {
                trek.press(cx, "secondary-z");
            }
            assert_eq!(trek.composer_text(cx), "");
        };
        ask(cx);
        trek.press(cx, "escape");
        assert_eq!(voice_phase(&trek, cx), Phase::Idle);
        cx.executor().advance_clock(SENDING);
        trek.render(cx);
        assert_eq!(trek.composer_text(cx), "Fix the test.", "esc keeps it");
        empty(cx);

        ask(cx);
        trek.type_text(cx, " Thanks");
        cx.executor().advance_clock(SENDING);
        trek.render(cx);
        assert_eq!(trek.composer_text(cx), "Fix the test. Thanks");
        assert_eq!(voice_phase(&trek, cx), Phase::Idle, "so does typing");
        empty(cx);

        ask(cx);
        trek.click(cx, "composer-text");
        assert_eq!(voice_phase(&trek, cx), Phase::Idle, "so does a click");
        cx.executor().advance_clock(SENDING);
        trek.render(cx);
        assert_eq!(trek.composer_text(cx), "Fix the test.");
        empty(cx);
        assert!(sent(&trek, cx, &id).is_empty());

        ask(cx);
        cx.executor().advance_clock(SENDING);
        trek.render(cx);
        assert_eq!(voice_phase(&trek, cx), Phase::Idle);
        assert_eq!(trek.composer_text(cx), "", "it went");
        assert_eq!(trek.thread_id(cx), id);
        assert_eq!(sent(&trek, cx, &id), ["Fix the test."]);
    });
}

/// Another thread, or the window behind others, while the wait runs: nothing goes anywhere, and
/// the words stay where they were said.
#[test]
fn send_it_sends_nothing_once_nobody_is_looking() {
    use trek_app::composer::voice::{Phase, SENDING};
    use trek_app::dictate::{Heard, fake};
    run(async |cx| {
        let dictation = fake::install();
        let trek = open(cx);
        in_front(&trek, cx);
        let said = "Fix the test. | Send it.";
        let behind = |cx: &mut gpui_kit::TestAppContext| {
            gpui_kit::VisualTestContext::from_window(trek.window, cx).deactivate_window();
            cx.run_until_parked();
        };

        let a = trek.quiet_thread(cx);
        say(&trek, cx, &dictation, said);
        dictation.hear(Heard::Final(paused(said)));
        trek.render(cx);
        assert_eq!(voice_phase(&trek, cx), Phase::Sending);
        let b = trek.quiet_thread(cx);
        cx.executor().advance_clock(SENDING);
        trek.render(cx);
        assert!(sent(&trek, cx, &a).is_empty() && sent(&trek, cx, &b).is_empty());
        assert_eq!(trek.composer_text(cx), "", "nothing follows into another");
        trek.update(cx, |ws, cx| ws.navigate(Route::Thread(a.clone()), cx));
        trek.render(cx);
        assert_eq!(trek.composer_text(cx), "Fix the test.");

        // Hidden during the wait.
        let c = trek.quiet_thread(cx);
        say(&trek, cx, &dictation, said);
        dictation.hear(Heard::Final(paused(said)));
        trek.render(cx);
        assert_eq!(voice_phase(&trek, cx), Phase::Sending);
        behind(cx);
        assert_eq!(voice_phase(&trek, cx), Phase::Idle);
        cx.executor().advance_clock(SENDING);
        trek.render(cx);
        assert_eq!(trek.composer_text(cx), "Fix the test.");
        assert!(sent(&trek, cx, &c).is_empty());

        // Hidden while the text settled, and back before it had: no wait even starts.
        in_front(&trek, cx);
        let d = trek.quiet_thread(cx);
        say(&trek, cx, &dictation, said);
        assert_eq!(voice_phase(&trek, cx), Phase::Finishing);
        behind(cx);
        in_front(&trek, cx);
        dictation.hear(Heard::Final(paused(said)));
        trek.render(cx);
        assert_eq!(voice_phase(&trek, cx), Phase::Idle);
        cx.executor().advance_clock(SENDING);
        trek.render(cx);
        assert_eq!(trek.composer_text(cx), "Fix the test.");
        assert!(sent(&trek, cx, &d).is_empty());
    });
}

/// Sending an older message that's being changed takes the conversation back to it: only a press
/// does that. And what's typed counts: "but don't" holds back what's said after it.
#[test]
fn send_it_is_words_where_sending_would_surprise() {
    use trek_app::composer::voice::{Phase, SENDING};
    use trek_app::dictate::{Heard, fake};
    run(async |cx| {
        let dictation = fake::install();
        let trek = open(cx);
        in_front(&trek, cx);
        let id = trek.quiet_thread(cx);
        let composer = cx.read(|cx| trek.root.read(cx).composer.clone());
        trek.window(cx, |window, cx| {
            composer.update(cx, |c, cx| {
                c.compose(&id, "Old words.", &[], Some("u1".into()), window, cx)
            })
        });
        let finish = |cx: &mut gpui_kit::TestAppContext, said: &str| {
            trek.click(cx, "voice-confirm");
            dictation.hear(Heard::Final(paused(said)));
            trek.render(cx);
            assert_eq!(voice_phase(&trek, cx), Phase::Idle);
            cx.executor().advance_clock(SENDING);
            trek.render(cx);
            assert!(sent(&trek, cx, &id).is_empty());
        };
        let said = "Fix the test. | Send it.";
        say(&trek, cx, &dictation, said);
        finish(cx, said);
        assert_eq!(trek.composer_text(cx), "Old words. Fix the test. Send it.");
        trek.press(cx, "escape");

        trek.type_text(cx, "Write the mail but don't");
        let said = "Post it. | Send it.";
        say(&trek, cx, &dictation, said);
        finish(cx, said);
        assert_eq!(
            trek.composer_text(cx),
            "Write the mail but don't Post it. Send it."
        );
    });
}

/// A take of only "send it" sends what's typed.
#[test]
fn send_it_alone_sends_what_is_typed() {
    use trek_app::composer::voice::{Phase, SENDING};
    use trek_app::dictate::{Heard, fake};
    run(async |cx| {
        let dictation = fake::install();
        let trek = open(cx);
        in_front(&trek, cx);
        let id = trek.quiet_thread(cx);
        // Nothing to send: those are words.
        trek.click(cx, "dictate");
        dictation.hear(Heard::Final("Send it.".into()));
        trek.render(cx);
        assert_eq!(voice_phase(&trek, cx), Phase::Idle);
        assert_eq!(trek.composer_text(cx), "Send it.");
        trek.press(cx, "secondary-z");
        assert_eq!(trek.composer_text(cx), "");

        trek.type_text(cx, "fix the test");
        trek.click(cx, "dictate");
        dictation.hear(Heard::Final("Send it.".into()));
        trek.render(cx);
        assert_eq!(voice_phase(&trek, cx), Phase::Sending);
        assert_eq!(trek.composer_text(cx), "fix the test");
        cx.executor().advance_clock(SENDING);
        trek.render(cx);
        assert_eq!(sent(&trek, cx, &id), ["fix the test"]);
    });
}

/// What's typed stays when words are said with some of it selected, and undo gives back exactly
/// what was there.
#[test]
fn dictating_with_a_selection_keeps_what_is_typed() {
    use trek_app::dictate::{Heard, fake};
    run(async |cx| {
        let dictation = fake::install();
        let trek = open(cx);
        for (select, raw, written) in [
            (
                "secondary-a",
                "one two Um, and a half.",
                "one two and a half.",
            ),
            (
                "shift-left",
                "one tw Um, and a half. o",
                "one tw and a half o",
            ),
        ] {
            trek.type_text(cx, "one two");
            trek.press(cx, select);
            trek.click(cx, "dictate");
            dictation.hear(Heard::Final("Um, and a half.".into()));
            trek.render(cx);
            assert_eq!(trek.composer_text(cx), written);
            trek.press(cx, "secondary-z");
            assert_eq!(trek.composer_text(cx), raw);
            trek.press(cx, "secondary-z");
            assert_eq!(trek.composer_text(cx), "one two");
            trek.press(cx, "secondary-a");
            trek.press(cx, "backspace");
        }
    });
}

/// "Scratch that" can leave nothing of a take: undo still brings back what was said.
#[test]
fn a_take_scratched_to_nothing_can_be_undone() {
    use trek_app::dictate::{Heard, fake};
    run(async |cx| {
        let dictation = fake::install();
        let trek = open(cx);
        trek.type_text(cx, "Note:");
        trek.click(cx, "dictate");
        dictation.hear(Heard::Final(paused("Make it red. | Scratch that.")));
        trek.render(cx);
        assert_eq!(trek.composer_text(cx), "Note:");
        trek.press(cx, "secondary-z");
        assert_eq!(trek.composer_text(cx), "Note: Make it red. Scratch that.");
        trek.press(cx, "secondary-z");
        assert_eq!(trek.composer_text(cx), "Note:");
    });
}

/// Dictation is told the project's names, and writes them as the project does.
#[test]
fn dictation_writes_the_projects_names() {
    use trek_app::dictate::{Heard, fake};
    run(async |cx| {
        let dictation = fake::install();
        let trek = open(cx);
        trek.type_text(cx, "About `ensure_permission`:");
        trek.click(cx, "dictate");
        let names = dictation.names();
        assert!(names.exact("ensure_permission").is_some());
        assert!(names.exact("usage").is_some(), "slash commands");
        dictation.hear(Heard::Final(
            "The ensure permission function is slow.".into(),
        ));
        trek.render(cx);
        assert_eq!(
            trek.composer_text(cx),
            "About `ensure_permission`: The ensure_permission function is slow."
        );
    });
}

/// Asking that's turned down says why and opens nothing: the toolbar stays, and the message is
/// as it was. A take that fails to start says why too, and lets go of what the ask opened.
#[test]
fn a_refused_ask_says_why_and_opens_nothing() {
    use trek_app::composer::voice::Phase;
    use trek_app::dictate::fake;
    run(async |cx| {
        let why = "Windows isn't letting Trek use the microphone. Turn on microphone access for desktop apps in Settings › Privacy & security › Microphone.";
        let dictation = fake::install();
        dictation.refuse(why);
        let trek = open(cx);
        let toasts = toasts(&trek, cx);
        trek.type_text(cx, "keep this");
        trek.click(cx, "dictate");
        assert_eq!(voice_phase(&trek, cx), Phase::Idle);
        assert_eq!(said(&toasts), [why]);
        assert_eq!(dictation.takes(), 0);
        assert!(!dictation.mic_open());
        trek.render(cx);
        assert!(trek.visible(cx, "dictate") && !trek.visible(cx, "voice-row"));
        assert_eq!(trek.composer_text(cx), "keep this");

        let dictation = fake::install();
        dictation.fail_start("Another app has the microphone to itself. Close it, then try again.");
        trek.click(cx, "dictate");
        assert_eq!(voice_phase(&trek, cx), Phase::Idle);
        assert_eq!(
            said(&toasts).last().map(String::as_str),
            Some("Another app has the microphone to itself. Close it, then try again.")
        );
        assert_eq!(dictation.abandoned(), 1, "what the ask opened is let go of");
        assert!(!dictation.mic_open());
        assert_eq!(trek.composer_text(cx), "keep this");
    });
}

/// Where Trek can't take dictation itself (on Windows, a PC whose processor can't run Trek's
/// on-device engine, and no package identity for Windows' own), the dimmed mic asks for the
/// system's own dictation (Windows' voice typing, Win+H) into the composer, the last resort, and
/// says why Trek's isn't there. Nothing of Trek's own opens.
#[test]
fn where_trek_cant_dictate_the_mic_opens_the_systems_dictation() {
    use trek_app::dictate::fake;
    run(async |cx| {
        let _windows = trek_app::words::pretend(true);
        let why = "This PC's processor can't run Trek's dictation, which needs AVX2. Press Win+H to dictate with Windows' voice typing instead.";
        let dictation = fake::install();
        dictation.unavailable(why);
        let trek = open(cx);
        let toasts = toasts(&trek, cx);
        trek.type_text(cx, "keep this");
        trek.render(cx);
        assert!(trek.visible(cx, "dictate-elsewhere") && !trek.visible(cx, "dictate"));
        trek.click(cx, "dictate-elsewhere");
        assert_eq!(
            dictation.system_opened(),
            1,
            "the system's dictation was asked for"
        );
        // The fake can't open it: the mic says why, as before.
        assert_eq!(said(&toasts), [why]);
        assert_eq!(dictation.takes(), 0);
        assert!(!dictation.mic_open());
        assert_eq!(trek.composer_text(cx), "keep this");
    });
}

/// A take given up lets go of the mic however it's given up: ✕ while it listens, another draft
/// mid-take, and another draft while the mic is still starting, whose ask is answered only after
/// the take was given up (as Windows answers once its recognizer is ready) and is abandoned
/// rather than started.
#[test]
fn a_take_given_up_lets_go_of_the_mic() {
    use trek_app::composer::voice::Phase;
    use trek_app::dictate::{Heard, fake};
    run(async |cx| {
        let dictation = fake::install();
        let trek = open(cx);
        let project = trek.project.clone();
        let draft = |trek: &Trek, cx: &mut gpui_kit::TestAppContext| {
            let project = project.clone();
            trek.update(cx, |ws, cx| {
                ws.navigate(
                    Route::Draft {
                        project: Some(project),
                    },
                    cx,
                )
            });
            trek.render(cx);
        };

        trek.click(cx, "dictate");
        dictation.hear(Heard::Partial("noise".into()));
        trek.render(cx);
        trek.click(cx, "voice-cancel");
        assert_eq!(voice_phase(&trek, cx), Phase::Idle);
        assert!(!dictation.mic_open(), "✕");
        assert_eq!(trek.composer_text(cx), "");

        trek.click(cx, "dictate");
        assert!(dictation.listening());
        trek.quiet_thread(cx);
        assert_eq!(voice_phase(&trek, cx), Phase::Idle);
        assert!(!dictation.mic_open(), "another draft mid-take");

        draft(&trek, cx);
        dictation.hold();
        trek.click(cx, "dictate");
        assert_eq!(voice_phase(&trek, cx), Phase::Asking, "the mic spins");
        trek.quiet_thread(cx);
        assert_eq!(voice_phase(&trek, cx), Phase::Idle);
        dictation.answer();
        cx.run_until_parked();
        assert_eq!(dictation.takes(), 2, "no take starts for it");
        assert_eq!(dictation.abandoned(), 1);
        assert!(!dictation.mic_open(), "the mic opened for it is let go of");
        assert_eq!(voice_phase(&trek, cx), Phase::Idle);

        // And the next take is as any other.
        draft(&trek, cx);
        trek.click(cx, "dictate");
        assert!(dictation.listening());
        assert_eq!(voice_phase(&trek, cx), Phase::Listening);
    });
}

/// The first take on a Windows PC waits for the speech model to download: the voice row comes up
/// in the toolbar's place with how far it's got (the text stays as typed, and editable), ✕ gives
/// it up (the download stops, nothing opens, no answer is waited for), and once the model is
/// there the take opens as any other.
#[test]
fn a_take_waiting_for_its_speech_model_shows_the_download() {
    use trek_app::composer::voice::{PREPARING, Phase};
    use trek_app::dictate::{Heard, Progress, fake};
    let model = |mb: u64| Progress {
        done: mb << 20,
        total: 147_951_465,
    };
    let said = |trek: &Trek, cx: &gpui_kit::TestAppContext| {
        cx.read(|cx| trek.root.read(cx).composer.read(cx).voice_preparing_text())
    };
    run(async |cx| {
        let dictation = fake::install();
        let trek = open(cx);
        trek.type_text(cx, "Note:");
        dictation.hold();
        dictation.downloading(Some(model(31)));
        trek.click(cx, "dictate");
        trek.render(cx);
        assert_eq!(voice_phase(&trek, cx), Phase::Preparing);
        assert_eq!(
            said(&trek, cx).as_deref(),
            Some("Getting dictation ready: 31 of 141 MB")
        );
        assert!(
            trek.visible(cx, "voice-row")
                && trek.visible(cx, "voice-preparing")
                && trek.visible(cx, "voice-cancel")
        );
        assert!(
            !trek.visible(cx, "send") && !trek.visible(cx, "dictate"),
            "the row is in the toolbar's place"
        );
        assert!(!dictation.mic_open(), "nothing listens yet");

        // It moves on as the download does, and the message is still what was typed.
        dictation.downloading(Some(model(100)));
        cx.executor().advance_clock(PREPARING);
        trek.render(cx);
        assert_eq!(
            said(&trek, cx).as_deref(),
            Some("Getting dictation ready: 100 of 141 MB")
        );
        assert_eq!(trek.composer_text(cx), "Note:");

        // ✕ gives it up: the download stops, and the toolbar is back as it was.
        trek.click(cx, "voice-cancel");
        trek.render(cx);
        assert_eq!(voice_phase(&trek, cx), Phase::Idle);
        assert_eq!(dictation.abandoned(), 1);
        assert_eq!(dictation.waiting(), 0, "its answer isn't waited for");
        assert_eq!(
            trek_app::dictate::getting_ready(),
            None,
            "the download stopped"
        );
        assert!(!dictation.mic_open());
        assert!(trek.visible(cx, "dictate") && !trek.visible(cx, "voice-row"));
        assert_eq!(trek.composer_text(cx), "Note:");

        // Again, to the end: the model is in, the mic opens, and the take is like any other.
        dictation.downloading(Some(model(141)));
        trek.click(cx, "dictate");
        trek.render(cx);
        assert_eq!(
            said(&trek, cx).as_deref(),
            Some("Getting dictation ready: 141 of 141 MB")
        );
        dictation.downloading(Some(Progress {
            done: 147_951_465,
            total: 147_951_465,
        }));
        cx.executor().advance_clock(PREPARING);
        trek.render(cx);
        assert_eq!(
            said(&trek, cx).as_deref(),
            Some("Getting dictation ready…"),
            "all of it there: loading"
        );
        dictation.downloading(None);
        dictation.answer();
        trek.render(cx);
        assert_eq!(voice_phase(&trek, cx), Phase::Listening);
        assert!(dictation.listening());
        assert!(!trek.visible(cx, "voice-preparing"));
        dictation.hear(Heard::Partial("make it so".into()));
        trek.render(cx);
        assert_eq!(voice_preview(&trek, cx).0, "Note: Make it so");
        assert_eq!(dictation.abandoned(), 1, "nothing more was given up");
    });
}

/// Where dictation needs a download the user has to say yes to (Windows, Linux), the first click of
/// the mic asks in the voice row, with its size: no leaves everything as it was, yes downloads and listens.
#[test]
fn a_speech_model_is_asked_about_before_it_downloads() {
    use trek_app::composer::voice::Phase;
    use trek_app::dictate::{Heard, fake};
    run(async |cx| {
        let dictation = fake::install();
        dictation.offer_model(147_951_465);
        let trek = open(cx);
        trek.type_text(cx, "Note:");
        trek.click(cx, "dictate");
        trek.render(cx);
        assert_eq!(voice_phase(&trek, cx), Phase::Offering);
        assert!(
            trek.visible(cx, "voice-row")
                && trek.visible(cx, "voice-offering")
                && trek.visible(cx, "voice-cancel")
                && trek.visible(cx, "voice-confirm")
        );
        let asks = cx.read(|cx| trek.root.read(cx).composer.read(cx).voice_offering_text());
        assert_eq!(asks.expect("a question").1, "Download 141 MB");
        assert!(!dictation.agreed() && !dictation.mic_open());
        assert_eq!(dictation.waiting(), 0, "nothing was asked of the system");

        // Esc is ✕: not now. The text is as it was, and the next click asks again.
        trek.press(cx, "escape");
        trek.render(cx);
        assert_eq!(voice_phase(&trek, cx), Phase::Idle);
        assert!(!dictation.agreed() && trek.visible(cx, "dictate"));
        assert_eq!(trek.composer_text(cx), "Note:");

        trek.click(cx, "dictate");
        trek.render(cx);
        trek.click(cx, "voice-confirm");
        trek.render(cx);
        assert!(dictation.agreed());
        assert_eq!(voice_phase(&trek, cx), Phase::Listening);
        dictation.hear(Heard::Partial("make it so".into()));
        trek.render(cx);
        assert_eq!(voice_preview(&trek, cx).0, "Note: Make it so");
    });
}

/// Study's Talk chip is there where Trek can dictate, and opens a take in the composer above it.
#[test]
fn studys_talk_chip_dictates_where_trek_can() {
    use trek_app::composer::voice::Phase;
    use trek_app::dictate::fake;
    run(async |cx| {
        let trek = open(cx);
        trek.update(cx, |ws, cx| ws.navigate(Route::Study, cx));
        trek.render(cx);
        assert!(
            !trek.visible(cx, "study-talk"),
            "no dictation here, no Talk"
        );
        let dictation = fake::install();
        trek.render(cx);
        assert!(trek.visible(cx, "study-talk"));
        trek.click(cx, "study-talk");
        assert!(dictation.listening(), "Talk opened a take");
        assert_eq!(voice_phase(&trek, cx), Phase::Listening);
    });
}

/// Commands use the input's atomic token editing, but retain their source spelling on send.
#[test]
fn slash_ghost_tab_chip_and_send() {
    run(async |cx| {
        let trek = open(cx);
        let id = slash_commands_for_test(&trek, cx);
        trek.type_text(cx, "/imp");
        assert_eq!(trek.composer_text(cx), "/imp");
        assert_eq!(
            slash_completion(&trek, cx),
            (Some("rove-codebase-architecture".into()), 0, 4)
        );
        trek.press(cx, "tab");
        assert_eq!(trek.composer_text(cx), "/improve-codebase-architecture ");
        assert_eq!(slash_completion(&trek, cx), (None, 1, 31));
        trek.press(cx, "enter");
        assert_eq!(trek.composer_text(cx), "");
        assert_eq!(slash_completion(&trek, cx).1, 0);
        assert!(trek.items(cx, &id).iter().any(|i| matches!(i, trek_core::store::Item::User { text, .. } if text.trim() == "/improve-codebase-architecture")));
    });
}

#[test]
fn slash_chip_backspace_and_arrows_are_atomic() {
    run(async |cx| {
        let trek = open(cx);
        slash_commands_for_test(&trek, cx);
        trek.type_text(cx, "/imp");
        trek.press(cx, "tab");
        trek.press(cx, "left"); // Before the trailing space, after the chip.
        assert_eq!(slash_completion(&trek, cx).2, 30);
        trek.press(cx, "left");
        assert_eq!(slash_completion(&trek, cx).2, 0);
        trek.press(cx, "right");
        assert_eq!(slash_completion(&trek, cx).2, 30);
        trek.press(cx, "backspace");
        assert_eq!(trek.composer_text(cx), " ");
        assert_eq!(slash_completion(&trek, cx).1, 0);
    });
}

#[test]
fn slash_ghost_escape_and_saved_draft_keep_only_typed_text() {
    run(async |cx| {
        let trek = open(cx);
        let id = slash_commands_for_test(&trek, cx);
        trek.type_text(cx, "/imp");
        assert!(slash_completion(&trek, cx).0.is_some());
        trek.press(cx, "escape");
        assert_eq!(trek.composer_text(cx), "/imp");
        assert_eq!(slash_completion(&trek, cx).0, None);
        // Reopen a live suggestion, then put this draft away without accepting it.
        trek.type_text(cx, "r");
        assert!(slash_completion(&trek, cx).0.is_some());
        trek.quiet_thread(cx);
        trek.update(cx, |ws, cx| ws.navigate(Route::Thread(id), cx));
        assert_eq!(trek.composer_text(cx), "/impr");
        assert_eq!(slash_completion(&trek, cx).0, None);
    });
}

fn slash_commands_for_test(trek: &Trek, cx: &mut gpui_kit::TestAppContext) -> String {
    let id = trek.quiet_thread(cx);
    let commands = ["improve-codebase-architecture", "improve-tests"]
        .into_iter()
        .map(|name| trek_agents::SlashCommand {
            name: name.into(),
            description: "Improve this project".into(),
            kind: trek_agents::CommandKind::Skill,
        })
        .collect();
    trek.update(cx, |ws, cx| {
        ws.apply_events(&id, vec![trek_agents::AgentEvent::Commands(commands)], cx)
    });
    id
}

fn slash_completion(trek: &Trek, cx: &gpui_kit::TestAppContext) -> (Option<String>, usize, usize) {
    cx.read(|cx| trek.root.read(cx).composer.read(cx).slash_completion(cx))
}

#[test]
fn slash_enter_picks_highlight_but_tab_accepts_first_ghost() {
    run(async |cx| {
        let trek = open(cx);
        slash_commands_for_test(&trek, cx);
        trek.type_text(cx, "/imp");
        trek.press(cx, "down");
        assert_eq!(
            slash_completion(&trek, cx).0.as_deref(),
            Some("rove-codebase-architecture")
        );
        trek.press(cx, "enter");
        assert_eq!(trek.composer_text(cx), "/improve-tests ");
        assert_eq!(slash_completion(&trek, cx).1, 1);
        trek.press(cx, "backspace"); // The delimiter.
        trek.press(cx, "backspace"); // The token.
        trek.type_text(cx, "/imp");
        trek.press(cx, "down");
        trek.press(cx, "tab");
        assert_eq!(trek.composer_text(cx), "/improve-codebase-architecture ");
        assert_eq!(slash_completion(&trek, cx).1, 1);
    });
}

/// With no row above or below the caret, Up and Page Up go to the start of the text, Down and
/// Page Down to its end; with one, they go to it.
#[test]
fn arrows_reach_the_ends_of_the_text() {
    run(async |cx| {
        let trek = open(cx);
        trek.type_text(cx, "alpha\nbravo\ncharlie");
        for (toward, back) in [("down", "up"), ("pagedown", "pageup")] {
            let text = trek.composer_text(cx);
            trek.press(cx, "left");
            trek.press(cx, "left");
            trek.press(cx, toward);
            trek.type_text(cx, ">");
            assert_eq!(trek.composer_text(cx), format!("{text}>"), "{toward}");

            trek.press(cx, "up");
            trek.type_text(cx, "-");
            let middle = trek.composer_text(cx);
            let row = middle.lines().nth(1).expect("the middle row");
            assert!(row.contains('-'), "up goes one row: {middle:?}");

            trek.press(cx, "up");
            trek.press(cx, back);
            trek.type_text(cx, "<");
            assert_eq!(trek.composer_text(cx), format!("<{middle}"), "{back}");
            // Back on the last row for the next pair.
            trek.press(cx, "down");
            trek.press(cx, "down");
            trek.press(cx, "down");
        }
    });
}

/// In a wrapped line scrolled out of view an arrow leaves the caret where it is, bringing it back
/// into view: there are rows above and below it, so it doesn't go to the ends of the text.
#[test]
fn arrows_in_a_wrapped_line_out_of_view_dont_reach_the_ends() {
    run(async |cx| {
        let trek = open(cx);
        let text = format!("{}{}", "wrapped ".repeat(100), "\nline".repeat(40));
        trek.type_text(cx, &text);
        for _ in 0..10 {
            trek.press(cx, "pageup");
        }
        trek.press(cx, "down");
        trek.press(cx, "down");
        for arrow in ["up", "down", "shift-up", "shift-down"] {
            trek.type_text(cx, "|");
            let card = trek.bounds(cx, "composer-card").expect("the composer");
            let wheel = gpui_kit::ScrollWheelEvent {
                position: card.center(),
                delta: gpui_kit::ScrollDelta::Pixels(gpui_kit::point(
                    gpui_kit::px(0.),
                    gpui_kit::px(-10_000.),
                )),
                ..Default::default()
            };
            trek.window(cx, |window, cx| {
                _ = window.dispatch_event(gpui_kit::InputEvent::to_platform_input(wheel), cx)
            });
            trek.render(cx);
            trek.press(cx, arrow);
            trek.type_text(cx, "^");
            let text = trek.composer_text(cx);
            assert!(text.contains("|^"), "{arrow}: {text:?}");
            // For the next arrow, only its own mark.
            trek.press(cx, "backspace");
            trek.press(cx, "backspace");
        }
    });
}

/// The messages and the composer end at the same place on both sides, in a pane too narrow for
/// their column and in one with room to spare.
#[test]
fn the_messages_edges_are_the_composers() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.send(cx, "mock:say Done.");
        trek.wait_done(cx, &id, trek_core::RunState::Idle).await;
        let ix = trek.item_ix(cx, &id, |i| {
            matches!(i, trek_core::store::Item::User { .. })
        });
        for width in [760., 1900.] {
            cx.simulate_window_resize(
                trek.window,
                gpui_kit::size(gpui_kit::px(width), gpui_kit::px(800.)),
            );
            trek.render(cx);
            let message = trek.bounds(cx, ("user-msg", ix)).expect("the message");
            let card = trek.bounds(cx, "composer-card").expect("the composer");
            assert_eq!(
                (message.left(), message.right()),
                (card.left(), card.right()),
                "{width}"
            );
        }
    });
}

/// The Photos picker's side of "Photos & videos…" (Mac), played by hand: what it says arrives on
/// `take_photos`'s channel as the picker sends it.
fn take_photos(
    trek: &Trek,
    cx: &mut gpui_kit::TestAppContext,
) -> async_channel::Sender<trek_app::photos::Picked> {
    let composer = cx.read(|cx| trek.root.read(cx).composer.clone());
    let (picked, rx) = async_channel::unbounded();
    trek.window(cx, |window, cx| {
        composer.update(cx, |c, cx| c.take_photos(rx, window, cx))
    });
    picked
}

/// A pick the picker kept at `path`.
fn kept(path: &std::path::Path, photo: bool) -> Result<Pick, Failed> {
    std::fs::write(path, b"x").unwrap();
    Ok(Pick {
        path: path.to_path_buf(),
        photo,
        name: "IMG_1".into(),
    })
}

use trek_app::photos::{Failed, Pick, Picked};

/// While picks are copied out of the library the strip shows them saving; then photos go on the
/// strip as thumbnails and videos as tiles, in the order picked, and one that couldn't be had says
/// so.
#[test]
fn picked_photos_and_videos_go_on_the_strip() {
    run(async |cx| {
        let trek = open(cx);
        let said = toasts(&trek, cx);
        trek.type_text(cx, "what's in these");
        let composer = cx.read(|cx| trek.root.read(cx).composer.clone());
        let picked = take_photos(&trek, cx);
        picked.try_send(Picked::Copying(4)).unwrap();
        cx.run_until_parked();
        assert_eq!(cx.read(|cx| composer.read(cx).attached()), (vec![], 4));
        let (a, clip, b) = (
            trek.project.join("IMG_1-a.jpeg"),
            trek.project.join("IMG_2-b.mov"),
            trek.project.join("IMG_3-c.png"),
        );
        let missing = Failed {
            name: "IMG_4".into(),
            why: "it isn't downloaded from iCloud".into(),
        };
        picked
            .try_send(Picked::Done(vec![
                kept(&a, true),
                kept(&clip, false),
                kept(&b, true),
                Err(missing),
            ]))
            .unwrap();
        cx.run_until_parked();
        assert_eq!(cx.read(|cx| composer.read(cx).attached()), (vec![a, b], 0));
        assert_eq!(trek.composer_text(cx), "what's in these");
        assert_eq!(tiles(&trek, cx), [clip.clone()]);
        assert_eq!(
            cx.read(|cx| composer.read(cx).written_text(cx)),
            format!("what's in these @{} ", clip.display())
        );
        assert_eq!(
            said.borrow()
                .iter()
                .map(|(m, _)| m.as_str())
                .collect::<Vec<_>>(),
            ["Couldn't attach IMG_4: it isn't downloaded from iCloud."]
        );
    });
}

/// Cancel (or Escape) closes the picker's channel without a word: nothing changes.
#[test]
fn a_cancelled_photos_pick_changes_nothing() {
    run(async |cx| {
        let trek = open(cx);
        trek.type_text(cx, "as it was");
        let composer = cx.read(|cx| trek.root.read(cx).composer.clone());
        drop(take_photos(&trek, cx));
        cx.run_until_parked();
        assert_eq!(cx.read(|cx| composer.read(cx).attached()), (vec![], 0));
        assert_eq!(trek.composer_text(cx), "as it was");
    });
}

/// Picks that come in after the user moved to another thread belong to the draft they were
/// picked for: the photo and the video are there on coming back, not in the thread.
#[test]
fn photos_picked_for_a_draft_stay_with_it() {
    run(async |cx| {
        let trek = open(cx);
        let project = trek.project.clone();
        let composer = cx.read(|cx| trek.root.read(cx).composer.clone());
        let picked = take_photos(&trek, cx);
        picked.try_send(Picked::Copying(2)).unwrap();
        cx.run_until_parked();
        let a = trek.quiet_thread(cx);
        let (photo, clip) = (
            trek.project.join("IMG_1-a.png"),
            trek.project.join("IMG_2-b.mp4"),
        );
        picked
            .try_send(Picked::Done(vec![kept(&photo, true), kept(&clip, false)]))
            .unwrap();
        cx.run_until_parked();
        assert_eq!(cx.read(|cx| composer.read(cx).attached()), (vec![], 0));
        assert_eq!(trek.composer_text(cx), "");
        trek.update(cx, |ws, cx| {
            ws.navigate(
                Route::Draft {
                    project: Some(project),
                },
                cx,
            )
        });
        assert_eq!(cx.read(|cx| composer.read(cx).attached().0), [photo]);
        assert_eq!(trek.composer_text(cx), "");
        assert_eq!(tiles(&trek, cx), [clip]);
        trek.update(cx, |ws, cx| ws.navigate(Route::Thread(a), cx));
        assert!(cx.read(|cx| composer.read(cx).attached().0).is_empty());
        assert!(tiles(&trek, cx).is_empty());
    });
}

/// Two files made in the project, by name.
fn files(trek: &Trek, names: [&str; 2]) -> (std::path::PathBuf, std::path::PathBuf) {
    let [a, b] = names.map(|n| {
        let p = trek.project.join(n);
        std::fs::write(&p, b"x").unwrap();
        p
    });
    (a, b)
}

/// The files on the composer's strip as tiles.
fn tiles(trek: &Trek, cx: &gpui_kit::TestAppContext) -> Vec<std::path::PathBuf> {
    cx.read(|cx| trek.root.read(cx).composer.read(cx).attached_files())
}

fn open_model_list(trek: &Trek, cx: &mut gpui_kit::TestAppContext) {
    trek.render(cx);
    trek.click(cx, "model-pill");
    trek.render(cx);
    // Its search has the keyboard from here.
    trek.click(cx, "mm-model");
    trek.render(cx);
}

fn chosen_model(trek: &Trek, cx: &mut gpui_kit::TestAppContext) -> Option<String> {
    trek.read(cx, |ws, _| ws.prefs().model)
}

/// With "Last selected", what's picked in the composer is what new threads start with: from a
/// thread too, and in a draft in no project after one whose project has its own. A change of
/// access alone, or a pick with it off, leaves the default as it was.
#[test]
fn new_threads_start_with_the_last_selected() {
    use trek_core::{Effort, HandHolding};
    run(async |cx| {
        let trek = open(cx);
        let defaults = |cx: &gpui_kit::TestAppContext| {
            trek.read(cx, |ws, _| {
                let g = &ws.settings.general;
                (g.default_model.clone(), g.default_effort)
            })
        };
        let before = defaults(cx);
        open_model_list(&trek, cx);
        trek.click(cx, "m-direct:mock-mock-swift");
        assert_eq!(defaults(cx), before, "a fixed default stays");

        trek.update(cx, |ws, cx| {
            ws.settings.general.last_selected = true;
            ws.save_settings(cx);
        });
        let id = trek.quiet_thread(cx);
        trek.update(cx, |ws, cx| ws.navigate(Route::Thread(id.clone()), cx));
        open_model_list(&trek, cx);
        trek.click(cx, "m-direct:mock-mock-deep");
        trek.render(cx);
        trek.click(cx, "model-pill");
        trek.render(cx);
        trek.click(cx, "mm-effort");
        trek.render(cx);
        trek.click(cx, "eff-low");
        let picked = (Some("mock-deep".to_string()), Effort::Low);
        assert_eq!(defaults(cx), picked);
        assert_eq!(
            trek_core::settings::Settings::load().general.default_model,
            picked.0,
            "saved for the next launch"
        );

        let project = trek.project.clone();
        trek.update(cx, |ws, cx| {
            ws.update_project_prefs(
                &project,
                |p| {
                    p.model = Some("mock-swift".into());
                    p.effort = Some(Effort::High);
                },
                cx,
            );
            ws.navigate(
                Route::Draft {
                    project: Some(project.clone()),
                },
                cx,
            );
        });
        assert_eq!(chosen_model(&trek, cx).as_deref(), Some("mock-swift"));
        trek.update(cx, |ws, cx| {
            ws.set_hand_holding(None, HandHolding::Auto, cx).unwrap();
        });
        assert_eq!(defaults(cx), picked, "the project's own isn't a pick");
        trek.update(cx, |ws, cx| ws.navigate(Route::Draft { project: None }, cx));
        let prefs = trek.read(cx, |ws, _| ws.prefs());
        assert_eq!((prefs.model, prefs.effort), picked);
    });
}

/// The model menu works without the mouse once its Model panel is up: typing narrows the list,
/// ↑ ↓ move through it, ↩ chooses and ⎋ closes.
#[test]
fn the_model_menu_is_driven_from_the_keyboard() {
    run(async |cx| {
        let trek = open(cx);
        open_model_list(&trek, cx);
        assert!(trek.visible(cx, "m-direct:mock-mock-swift"));
        assert!(trek.visible(cx, "m-direct:mock-mock-deep"));
        // ↓ to the second row, ↩ picks it.
        trek.press(cx, "down");
        trek.press(cx, "enter");
        assert_eq!(chosen_model(&trek, cx).as_deref(), Some("mock-deep"));
        trek.render(cx);
        assert!(!trek.visible(cx, "mm-model"), "the menu closed");
        // Typing narrows it; ↩ takes the first match.
        open_model_list(&trek, cx);
        trek.type_text(cx, "swift");
        trek.render(cx);
        assert!(trek.visible(cx, "m-direct:mock-mock-swift"));
        assert!(!trek.visible(cx, "m-direct:mock-mock-deep"));
        trek.press(cx, "enter");
        assert_eq!(chosen_model(&trek, cx).as_deref(), Some("mock-swift"));
        // ⎋ closes it with nothing changed.
        open_model_list(&trek, cx);
        trek.press(cx, "down");
        trek.press(cx, "escape");
        trek.render(cx);
        assert!(!trek.visible(cx, "mm-model"));
        assert_eq!(chosen_model(&trek, cx).as_deref(), Some("mock-swift"));
    });
}

/// An agent that can't run (signed out, a server that isn't running) is still on the rail,
/// dimmed, and its panel says why and where to put it right.
#[test]
fn an_agent_that_needs_sign_in_is_in_the_model_menu_with_the_reason() {
    use trek_core::AgentId;
    use trek_core::detect::{Availability, DetectedAgent};
    run(async |cx| {
        let trek = open(cx);
        trek.update(cx, |ws, cx| {
            ws.agents = vec![DetectedAgent {
                agent: AgentId::Codex,
                name: "Codex".into(),
                path: None,
                version: None,
                availability: Availability::NeedsLogin,
                models: vec![],
                install_hint: None,
            }];
            cx.notify();
        });
        let listed = trek.read(cx, |ws, _| ws.unready_agents());
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].0, AgentId::Codex);
        assert_eq!(listed[0].2.says("Codex"), "Codex needs you to sign in.");
        open_model_list(&trek, cx);
        assert!(trek.visible(cx, "rail-codex"));
        trek.click(cx, "rail-codex");
        trek.render(cx);
        assert!(trek.visible(cx, "model-empty") && trek.visible(cx, "model-fix"));
        trek.click(cx, "model-fix");
        trek.render(cx);
        assert_eq!(
            trek.read(cx, |ws, _| ws.route.clone()),
            Route::Settings(trek_app::workspace::SettingsPage::Agents)
        );
    });
}

/// A provider that gave no models says so and points at its settings, instead of "No models
/// match." with nothing typed.
#[test]
fn a_provider_with_no_models_does_not_say_no_models_match() {
    run(async |cx| {
        let trek = open(cx);
        trek.update(cx, |ws, cx| {
            ws.settings.api_providers.push("ollama".into());
            cx.notify();
        });
        open_model_list(&trek, cx);
        trek.click(cx, "rail-direct:ollama");
        trek.render(cx);
        assert!(trek.visible(cx, "model-fix"), "a way to Models");
        trek.type_text(cx, "zzz");
        trek.render(cx);
        // A name typed is offered as it is ("Use \"zzz\""): nothing is wrong, nothing to fix.
        assert!(trek.visible(cx, "m-custom-zzz") && !trek.visible(cx, "model-fix"));
    });
}

/// Ollama running with no model yet is on the model menu's rail all the same: its panel says how
/// to get one and links to Models, and a model pulled afterwards shows (and is pickable)
/// without restarting Trek.
#[test]
fn a_running_ollama_with_no_models_is_on_the_rail_and_a_pulled_model_shows() {
    use trek_core::AgentId;
    use trek_core::catalog::ModelInfo;
    use trek_core::detect::{Availability, DetectedAgent};
    run(async |cx| {
        let trek = open(cx);
        let ollama = AgentId::Direct("ollama".into());
        trek.update(cx, |ws, cx| {
            ws.agents.push(DetectedAgent {
                agent: ollama.clone(),
                name: "Ollama".into(),
                path: None,
                version: None,
                availability: Availability::Ready,
                models: vec![],
                install_hint: None,
            });
            cx.notify();
        });
        // Nothing to pick yet, so it isn't one of the agents a session can use; the rail has it.
        trek.read(cx, |ws, _| {
            assert!(!ws.ready_agents().contains(&ollama));
            assert!(ws.picker_agents().contains(&ollama));
            assert!(ws.local_server_running("ollama"));
        });
        open_model_list(&trek, cx);
        assert!(
            trek.visible(cx, "rail-direct:ollama"),
            "Ollama is on the rail"
        );
        trek.click(cx, "rail-direct:ollama");
        trek.render(cx);
        assert!(
            trek.visible(cx, "model-empty"),
            "the empty state says what to do"
        );
        assert!(trek.visible(cx, "model-fix"), "and links to Models");
        // A model pulled meanwhile (the menu asked Ollama again when it opened): listed, and Ollama
        // is an agent a session can use.
        trek.update(cx, |ws, cx| {
            ws.direct_models.insert(
                "ollama".into(),
                vec![ModelInfo {
                    id: "qwen3-coder".into(),
                    name: "qwen3-coder".into(),
                    efforts: vec![],
                    tier: 0,
                    fast: None,
                    context: None,
                    caps: None,
                    about: None,
                    older: false,
                }],
            );
            cx.notify();
        });
        trek.render(cx);
        assert!(trek.visible(cx, "m-direct:ollama-qwen3-coder"));
        assert!(!trek.visible(cx, "model-empty"));
        assert!(trek.read(cx, |ws, _| ws.ready_agents().contains(&ollama)));
        // A server that isn't running is still where it was: dimmed, with its reason.
        trek.update(cx, |ws, cx| {
            ws.direct_models.clear();
            for a in &mut ws.agents {
                if a.agent == ollama {
                    a.availability = Availability::Offline;
                }
            }
            cx.notify();
        });
        trek.read(cx, |ws, _| {
            assert!(!ws.picker_agents().contains(&ollama));
            assert!(ws.unready_agents().iter().any(|(a, ..)| *a == ollama));
        });
    });
}

/// A model on this computer takes no effort: its menu has no Effort row and its pill no signal
/// bars, where a model with levels keeps both.
#[test]
fn a_local_model_has_no_effort_to_pick() {
    use trek_core::AgentId;
    use trek_core::catalog::ModelInfo;
    run(async |cx| {
        let trek = open(cx);
        trek.render(cx);
        trek.click(cx, "model-pill");
        trek.render(cx);
        assert!(
            trek.visible(cx, "mm-effort"),
            "the mock's models have levels"
        );
        trek.press(cx, "escape");
        trek.update(cx, |ws, cx| {
            ws.direct_models.insert(
                "ollama".into(),
                vec![ModelInfo {
                    id: "llama3".into(),
                    name: "llama3".into(),
                    efforts: vec![],
                    tier: 0,
                    fast: None,
                    context: None,
                    caps: None,
                    about: None,
                    older: false,
                }],
            );
            ws.settings.api_providers.push("ollama".into());
            let mut prefs = ws.prefs();
            prefs.agent = AgentId::Direct("ollama".into());
            prefs.model = Some("llama3".into());
            ws.set_prefs(prefs, cx);
        });
        trek.render(cx);
        trek.click(cx, "model-pill");
        trek.render(cx);
        assert!(trek.visible(cx, "mm-model"));
        assert!(!trek.visible(cx, "mm-effort"));
    });
}

/// A microphone or Speech Recognition that's turned off for Trek is said once, in the same words
/// however it was refused, with a button that opens the system's pane for it.
#[test]
fn a_refused_microphone_offers_the_privacy_pane() {
    use trek_app::dictate::fake;
    use trek_app::permissions::Permission;
    use trek_app::workspace::UndoAction;
    run(async |cx| {
        let dictation = fake::install();
        dictation.refuse(trek_app::dictate::mic_refused());
        let trek = open(cx);
        let toasts = toasts(&trek, cx);
        trek.click(cx, "dictate");
        let (message, undo) = toasts.borrow().last().cloned().unwrap();
        assert_eq!(message, "Trek needs microphone access to dictate.");
        assert!(matches!(
            undo,
            Some(UndoAction::OpenPrivacy(Permission::Microphone))
        ));
        trek.update(cx, |ws, cx| ws.undo(undo.unwrap(), cx));
        assert_eq!(
            trek_app::permissions::fake::opened().last(),
            Some(&Permission::Microphone)
        );
        // Speech Recognition has its own pane.
        let dictation = fake::install();
        dictation.refuse(trek_app::dictate::speech_refused());
        trek.click(cx, "dictate");
        let (_, undo) = toasts.borrow().last().cloned().unwrap();
        assert!(matches!(
            undo,
            Some(UndoAction::OpenPrivacy(Permission::SpeechRecognition))
        ));
    });
}

/// An agent that reported no plan mode can't be put in it: the pill says so, and a message with
/// Plan on stays in the prompt with a note, instead of going and being refused.
#[test]
fn plan_mode_for_an_agent_with_none_is_said_before_the_message_goes() {
    use trek_agents::AcpInfo;
    use trek_core::AgentId;
    run(async |cx| {
        let trek = open(cx);
        trek.update(cx, |ws, cx| {
            ws.acp_info.insert(
                "opencode".into(),
                Ok(AcpInfo {
                    plan: Some(false),
                    ..Default::default()
                }),
            );
            let mut prefs = ws.prefs();
            prefs.agent = AgentId::OpenCode;
            prefs.plan = true;
            ws.set_prefs(prefs, cx);
        });
        let toasts = toasts(&trek, cx);
        trek.render(cx);
        trek.type_text(cx, "make a plan");
        trek.press(cx, "enter");
        assert_eq!(trek.composer_text(cx), "make a plan");
        assert!(matches!(
            trek.read(cx, |ws, _| ws.route.clone()),
            Route::Draft { .. }
        ));
        assert_eq!(
            said(&toasts),
            ["OpenCode has no plan mode. Turn Plan off to send this."]
        );
        // The pill turns it off, and can't turn it on again.
        trek.click(cx, "plan-pill");
        assert!(!trek.read(cx, |ws, _| ws.prefs().plan));
        trek.click(cx, "plan-pill");
        assert!(!trek.read(cx, |ws, _| ws.prefs().plan));
        assert_eq!(
            trek.read(cx, |ws, _| ws.plan_unavailable(&AgentId::OpenCode)),
            Some("OpenCode has no plan mode.".to_string())
        );
        assert_eq!(
            trek.read(cx, |ws, _| ws.plan_unavailable(&AgentId::ClaudeCode)),
            None
        );
    });
}

/// `$name` looks for a skill by its name: a word that is only in a description (`echo $project`)
/// finds none, so ↩ still sends.
#[test]
fn a_dollar_word_finds_skills_by_name_not_description() {
    run(async |cx| {
        let trek = open(cx);
        slash_commands_for_test(&trek, cx);
        let picks = |trek: &Trek, cx: &gpui_kit::TestAppContext| {
            cx.read(|cx| trek.root.read(cx).composer.read(cx).picks(cx))
        };
        trek.type_text(cx, "echo $project");
        assert!(picks(&trek, cx).is_empty(), "{:?}", picks(&trek, cx));
        for _ in 0..13 {
            trek.press(cx, "backspace");
        }
        trek.type_text(cx, "run $improve");
        assert_eq!(picks(&trek, cx).len(), 2, "{:?}", picks(&trek, cx));
    });
}

/// `/perm` lists the command once: its levels are what's typed after it, not rows of their own.
#[test]
fn the_slash_menu_lists_a_command_once() {
    run(async |cx| {
        let trek = open(cx);
        trek.type_text(cx, "/perm");
        let picks = cx.read(|cx| trek.root.read(cx).composer.read(cx).picks(cx));
        assert_eq!(picks, ["/permissions"]);
        for _ in 0..5 {
            trek.press(cx, "backspace");
        }
        trek.type_text(cx, "/consult");
        let picks = cx.read(|cx| trek.root.read(cx).composer.read(cx).picks(cx));
        assert_eq!(picks, ["/consult"]);
    });
}

/// The / picker lies over the end of the transcript's last turn: its copy, undo and retry
/// buttons, its changes. A click on a picker row picks that row and presses nothing under it (it
/// went through: a pick over the copy button copied the turn too).
#[test]
fn a_click_on_the_picker_stays_off_the_transcript_under_it() {
    use gpui_kit::ElementId;
    use gpui_kit::base::test_support::{ElementSnapshot, snapshots};
    use trek_core::{Effort, HandHolding};
    run(async |cx| {
        let trek = open(cx);
        let project = trek.project.clone();
        trek.update(cx, |ws, cx| {
            let t = ws
                .store
                .create_thread(
                    Some(&project),
                    mock(),
                    None,
                    Effort::Medium,
                    HandHolding::Auto,
                )
                .expect("thread");
            store_items(&ws.store, &t.id, transcript(12));
            ws.reload(cx);
            ws.navigate(Route::Thread(t.id.clone()), cx);
        });
        trek.render(cx);
        trek.type_text(cx, "/");
        trek.render(cx);
        assert!(trek.visible(cx, "picker-list"), "the / picker");
        let named = |s: &ElementSnapshot, name: &str| {
            s.visible()
                && matches!(
                    s.path().last(),
                    Some(ElementId::NamedInteger(n, _)) if n.as_ref() == name
                )
        };
        // The files the last turn changed, listed in its card while the card is open.
        let listed = |trek: &Trek, cx: &mut gpui_kit::TestAppContext| {
            trek.window(cx, |window, _| {
                snapshots(window).iter().any(|s| {
                    s.visible()
                        && matches!(s.path().last(), Some(ElementId::Name(n)) if n.starts_with("changed-"))
                })
            })
        };
        let open = listed(&trek, cx);
        // A picker row with a button of the last turn under it: copy, or its changes' header.
        let (under, pick, at) = trek
            .window(cx, |window, _| {
                let all = snapshots(window);
                ["copy-turn", "changes-head"].into_iter().find_map(|name| {
                    let b = all.iter().find(|s| named(s, name))?.bounds();
                    all.iter().filter(|s| named(s, "pick")).find_map(|p| {
                        let both = p.bounds().intersect(&b);
                        let room = gpui_kit::px(4.);
                        (both.size.width > room && both.size.height > room).then(|| {
                            (
                                name,
                                p.path().last().cloned().expect("id"),
                                both.center() - p.bounds().origin,
                            )
                        })
                    })
                })
            })
            .expect("a button of the last turn under a picker row");
        cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string("before".into()));
        trek.window(cx, |window, cx| {
            gpui_kit::test::TestWindowExt::click_at(window, pick, at, cx)
        });
        trek.render(cx);
        assert_eq!(
            cx.read_from_clipboard().and_then(|c| c.text()).as_deref(),
            Some("before"),
            "the turn under it wasn't copied"
        );
        assert_eq!(listed(&trek, cx), open, "{under}: its changes didn't fold");
        let text = trek.composer_text(cx);
        assert!(
            text.starts_with('/') && text.trim().len() > 1,
            "the row was picked: {text:?}"
        );
    });
}

/// Over a background picture, a new thread's chips and the line under its card lie on the card's
/// own ground, so they read whatever the picture is there. A thread, whose text its art's scrim
/// holds, and a pane with no picture in it keep them bare.
#[test]
fn a_new_threads_chips_have_a_ground_of_their_own_over_art() {
    use trek_core::settings::BackgroundPlacement as Place;
    const GROUNDS: [&str; 2] = ["ground-project", "ground-place"];
    run(async |cx| {
        let trek = open(cx);
        let grounds = |trek: &Trek, cx: &mut gpui_kit::TestAppContext| {
            trek.render(cx);
            GROUNDS.map(|id| trek.visible(cx, id))
        };
        let show =
            |trek: &Trek, cx: &mut gpui_kit::TestAppContext, art: Option<&str>, place: Place| {
                let art = art.map(str::to_string);
                trek.update(cx, |ws, cx| {
                    ws.settings.appearance.background = art;
                    ws.settings.appearance.background_placement = place;
                    cx.notify();
                });
            };
        assert_eq!(grounds(&trek, cx), [false; 2], "no picture");
        let bare = trek.bounds(cx, "open-terminal").expect("Terminal");

        for place in [Place::NewThread, Place::Chat] {
            show(&trek, cx, Some("builtin:night"), place);
            assert_eq!(grounds(&trek, cx), [true; 2], "{place:?}");
            for (ground, chip) in [
                ("ground-project", "project-picker"),
                ("ground-place", "env-local"),
            ] {
                let ground = trek.bounds(cx, ground).expect("the ground");
                let chip = trek.bounds(cx, chip).expect("the chip");
                assert_eq!(ground, chip, "{place:?}: the ground has the chip's shape");
            }
            // The line has room round its words, and both its ends stay in the strip.
            let strip = trek.bounds(cx, "composer-status").expect("the strip");
            let lead = trek.bounds(cx, "composer-lead").expect("where it runs");
            let terminal = trek.bounds(cx, "open-terminal").expect("Terminal");
            assert!(
                terminal.size.width > bare.size.width,
                "{terminal:?} {bare:?}"
            );
            assert!(
                strip.left() <= lead.left()
                    && lead.right() < terminal.left()
                    && terminal.right() <= strip.right(),
                "{lead:?} {terminal:?} in {strip:?}"
            );
        }

        // In the sidebar the art is nowhere near them.
        show(&trek, cx, Some("builtin:night"), Place::Everywhere);
        assert_eq!(grounds(&trek, cx), [false; 2], "sidebar");
        // Nor has a thread any ground under its line.
        show(&trek, cx, Some("builtin:night"), Place::Chat);
        trek.quiet_thread(cx);
        trek.render(cx);
        assert_eq!(
            trek.bounds(cx, "open-terminal")
                .expect("Terminal")
                .size
                .height,
            bare.size.height
        );
    });
}

/// A new line carries a list on, as in Notes: the same bullet, the next number; on an empty item
/// it ends the list. On any other line it's a plain new line.
#[test]
fn a_new_line_carries_a_list_on() {
    run(async |cx| {
        let trek = open(cx);
        trek.type_text(cx, "- milk");
        trek.press(cx, "shift-enter");
        assert_eq!(trek.composer_text(cx), "- milk\n- ");
        trek.type_text(cx, "eggs");
        trek.press(cx, "shift-enter");
        trek.press(cx, "shift-enter");
        assert_eq!(trek.composer_text(cx), "- milk\n- eggs\n");
        trek.type_text(cx, "9. nine");
        trek.press(cx, "shift-enter");
        assert_eq!(trek.composer_text(cx), "- milk\n- eggs\n9. nine\n10. ");
        trek.press(cx, "shift-enter");
        trek.type_text(cx, "plain");
        trek.press(cx, "shift-enter");
        assert_eq!(trek.composer_text(cx), "- milk\n- eggs\n9. nine\nplain\n");
    });
}

// ---------- The prediction after the caret ----------

/// Trek's window comes to the front: a model is asked only while someone is at the prompt.
fn in_front(trek: &Trek, cx: &mut gpui_kit::TestAppContext) {
    trek.window(cx, |window, _| window.activate_window());
    cx.run_until_parked();
}

/// A model in place of the one that writes predictions (Apple's, on a Mac): it answers with what
/// `answer` returns, and keeps what it was asked. The window is brought to the front.
fn predicting(
    trek: &Trek,
    cx: &mut gpui_kit::TestAppContext,
    answer: impl Fn(&trek_predict::Asked) -> Option<String> + Send + 'static,
) -> std::sync::Arc<trek_predict::Scripted> {
    let model = std::sync::Arc::new(trek_predict::Scripted::new(answer));
    let stand_in = model.clone();
    trek.update(cx, |ws, cx| {
        ws.predicting.stand_in = Some(stand_in);
        cx.notify();
    });
    in_front(trek, cx);
    model
}

/// A model that finishes the word being typed with "ing", and goes on as a model does (" and
/// show me the result", which isn't kept: only the word's end is).
fn finishing() -> impl Fn(&trek_predict::Asked) -> Option<String> + Send + 'static {
    move |asked| {
        let typed = asked
            .prompt
            .rsplit_once("Unfinished message: ")
            .and_then(|(_, typed)| typed.strip_suffix("\nFinished message:"))?;
        Some(format!("{typed}ing and show me the result"))
    }
}

/// The grey text after the caret, if any.
fn prediction(trek: &Trek, cx: &gpui_kit::TestAppContext) -> Option<String> {
    cx.read(|cx| trek.root.read(cx).composer.read(cx).prediction(cx))
}

/// How many times the composer has asked a model.
fn predictions_asked(trek: &Trek, cx: &gpui_kit::TestAppContext) -> usize {
    cx.read(|cx| trek.root.read(cx).composer.read(cx).predictions_asked())
}

/// Wait for a prediction to be on screen.
async fn predicted(trek: &Trek, cx: &mut gpui_kit::TestAppContext) -> String {
    trek.wait_until(cx, "a prediction", |trek, cx| {
        // The pause before a model is asked is the test clock's; its answer comes in real time.
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(200));
        prediction(trek, cx).is_some()
    })
    .await;
    prediction(trek, cx).expect("a prediction")
}

/// Let every pause pass, and any answer on its way arrive: what's on screen after is all there
/// will be.
async fn settle(trek: &Trek, cx: &mut gpui_kit::TestAppContext) {
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(2));
    trek.wait_until(cx, "the model's answer", |trek, cx| {
        cx.read(|cx| !trek.root.read(cx).composer.read(cx).prediction_on_its_way())
    })
    .await;
}

/// Nothing is guessed for an empty prompt, even once the agent's turn has ended. A pause in a
/// word brings its end in grey, written with the conversation in view. It's no part of the
/// prompt's text until Tab takes it, and taking it sends nothing.
#[test]
fn a_word_is_finished_after_a_pause_and_tab_takes_it() {
    run(async |cx| {
        let trek = open(cx);
        let model = predicting(&trek, cx, finishing());
        let id = trek.send(cx, "Show a short answer");
        trek.wait_done(cx, &id, trek_core::RunState::Idle).await;
        settle(&trek, cx).await;
        assert_eq!(prediction(&trek, cx), None, "no guess at a next message");
        assert_eq!(predictions_asked(&trek, cx), 0);

        trek.type_text(cx, "now keep zipp");
        assert_eq!(predicted(&trek, cx).await, "ing");
        assert_eq!(trek.composer_text(cx), "now keep zipp", "it isn't typed");
        let asked = model.asked();
        assert_eq!(asked.len(), 1);
        assert!(
            asked[0].prompt.contains("Person: Show a short answer"),
            "{}",
            asked[0].prompt
        );
        assert!(
            asked[0].prompt.contains("Assistant: "),
            "{}",
            asked[0].prompt
        );

        trek.press(cx, "tab");
        assert_eq!(trek.composer_text(cx), "now keep zipping");
        assert_eq!(prediction(&trek, cx), None);
        // Nothing was sent, and nothing more is offered for the word just taken.
        settle(&trek, cx).await;
        assert_eq!(sent(&trek, cx, &id), ["Show a short answer"]);
        assert_eq!(trek.read(cx, |ws, _| ws.turn_running(&id)), false);
        assert_eq!(prediction(&trek, cx), None);
        assert_eq!(predictions_asked(&trek, cx), 1);
        // Return sends it, as anything typed.
        trek.press(cx, "enter");
        assert_eq!(
            sent(&trek, cx, &id),
            ["Show a short answer", "now keep zipping"]
        );
    });
}

/// While typing, a pause in a word brings its end. Typing what it says keeps it (and asks
/// nothing again); typing anything else puts it away at once.
#[test]
fn a_pause_in_a_word_finishes_it_and_typing_through_keeps_it() {
    run(async |cx| {
        let trek = open(cx);
        let model = predicting(&trek, cx, finishing());
        trek.quiet_thread(cx);
        // Typed in three goes without a pause: one request, for all of it.
        trek.type_text(cx, "run");
        trek.type_text(cx, " the");
        trek.type_text(cx, " zipp");
        assert_eq!(prediction(&trek, cx), None, "not before the pause");
        assert_eq!(predictions_asked(&trek, cx), 0);
        assert_eq!(predicted(&trek, cx).await, "ing");
        assert_eq!(predictions_asked(&trek, cx), 1);
        assert!(
            model.asked()[0]
                .prompt
                .ends_with("Unfinished message: run the zipp\nFinished message:"),
            "{}",
            model.asked()[0].prompt
        );
        assert_eq!(trek.composer_text(cx), "run the zipp");

        // Typed through: it moves on past what was typed.
        trek.type_text(cx, "i");
        assert_eq!(prediction(&trek, cx).as_deref(), Some("ng"));
        settle(&trek, cx).await;
        assert_eq!(predictions_asked(&trek, cx), 1, "nothing asked again");

        // Anything else puts it away at once.
        trek.type_text(cx, "x");
        assert_eq!(prediction(&trek, cx), None);
        assert_eq!(trek.composer_text(cx), "run the zippix");
    });
}

/// After a space no word is being typed, so nothing is offered: not even where the message has
/// the same words earlier and goes on after them. The next word is finished once it's started.
#[test]
fn after_a_space_nothing_is_offered() {
    run(async |cx| {
        let trek = open(cx);
        let model = predicting(&trek, cx, finishing());
        trek.quiet_thread(cx);
        trek.type_text(cx, "now run the zipp fast_tests and now run the zipp ");
        settle(&trek, cx).await;
        assert_eq!(prediction(&trek, cx), None);
        trek.type_text(cx, "fas");
        assert_eq!(predicted(&trek, cx).await, "t_tests");
        // The message's own word: the model is asked for neither.
        assert!(model.asked().is_empty());
    });
}

/// The next-word key takes a prediction, as Tab does; with none up, it moves the caret as it
/// always did.
#[test]
fn the_next_word_key_takes_a_prediction() {
    run(async |cx| {
        let trek = open(cx);
        predicting(&trek, cx, finishing());
        trek.quiet_thread(cx);
        let next_word = if cfg!(target_os = "macos") {
            "alt-right"
        } else {
            "ctrl-right"
        };
        trek.type_text(cx, "then keep zipp");
        assert_eq!(predicted(&trek, cx).await, "ing");
        trek.press(cx, next_word);
        assert_eq!(trek.composer_text(cx), "then keep zipping");
        assert_eq!(prediction(&trek, cx), None);

        // With no prediction the key is the caret's: from the start, past the first word.
        let all = if cfg!(target_os = "macos") {
            "cmd-a"
        } else {
            "ctrl-a"
        };
        trek.press(cx, all);
        trek.press(cx, "left");
        assert_eq!(slash_completion(&trek, cx).2, 0);
        trek.press(cx, next_word);
        assert_eq!(slash_completion(&trek, cx).2, 4);
        assert_eq!(trek.composer_text(cx), "then keep zipping");
    });
}

/// Esc puts a prediction away and leaves what's typed alone; nothing is offered for that text
/// again, and more typing brings the next.
#[test]
fn escape_puts_a_prediction_away_for_good() {
    run(async |cx| {
        let trek = open(cx);
        predicting(&trek, cx, finishing());
        trek.quiet_thread(cx);
        trek.type_text(cx, "run the zipp");
        assert_eq!(predicted(&trek, cx).await, "ing");
        trek.press(cx, "escape");
        assert_eq!(prediction(&trek, cx), None);
        assert_eq!(trek.composer_text(cx), "run the zipp");
        settle(&trek, cx).await;
        assert_eq!(prediction(&trek, cx), None);
        assert_eq!(predictions_asked(&trek, cx), 1);
        // More typing brings the next.
        trek.type_text(cx, " twice and zapp");
        assert_eq!(trek.composer_text(cx), "run the zipp twice and zapp");
        assert_eq!(predicted(&trek, cx).await, "ing");
        assert_eq!(predictions_asked(&trek, cx), 2);
        // Put away, Tab is the prompt's own again: nothing of the prediction comes with it.
        trek.press(cx, "escape");
        assert_eq!(prediction(&trek, cx), None);
        trek.press(cx, "tab");
        assert!(
            !trek.composer_text(cx).contains("zapping"),
            "{:?}",
            trek.composer_text(cx)
        );
    });
}

/// A `/` command's own grey completion, the pickers and the arrows are as they were: no
/// prediction is asked for or shown while one is up, and Tab picks from it.
#[test]
fn predictions_keep_out_of_the_way_of_commands_pickers_and_arrows() {
    run(async |cx| {
        let trek = open(cx);
        predicting(&trek, cx, finishing());
        slash_commands_for_test(&trek, cx);
        // A command: its own completion, and Tab takes that.
        trek.type_text(cx, "/imp");
        settle(&trek, cx).await;
        assert_eq!(prediction(&trek, cx), None);
        assert_eq!(predictions_asked(&trek, cx), 0);
        assert_eq!(
            slash_completion(&trek, cx).0.as_deref(),
            Some("rove-codebase-architecture")
        );
        trek.press(cx, "tab");
        assert_eq!(trek.composer_text(cx), "/improve-codebase-architecture ");
        settle(&trek, cx).await;
        assert_eq!(
            predictions_asked(&trek, cx),
            0,
            "a command is not a sentence"
        );
        trek.press(cx, "backspace");
        trek.press(cx, "backspace");
        assert_eq!(trek.composer_text(cx), "");

        // The @ picker open: Esc closes it, and only it.
        trek.type_text(cx, "look at @");
        settle(&trek, cx).await;
        assert_eq!(prediction(&trek, cx), None);
        assert_eq!(predictions_asked(&trek, cx), 0);
        trek.press(cx, "escape");
        assert_eq!(trek.composer_text(cx), "look at @");

        // The arrows move the caret, prediction or not: nothing is taken, nothing sent.
        trek.press(cx, "backspace");
        trek.type_text(cx, "the zipp");
        assert_eq!(predicted(&trek, cx).await, "ing");
        trek.press(cx, "up");
        trek.press(cx, "down");
        assert_eq!(trek.composer_text(cx), "look at the zipp");
        // With the caret anywhere but the end there's nothing to take.
        trek.press(cx, "left");
        assert_eq!(prediction(&trek, cx), None);
        trek.press(cx, "tab");
        assert!(
            !trek.composer_text(cx).contains("zipping"),
            "{:?}",
            trek.composer_text(cx)
        );
    });
}

/// An input method composing a word has the keys: the prediction is gone while it does, and
/// nothing is asked for half a word.
#[test]
fn an_input_method_composing_has_no_prediction() {
    run(async |cx| {
        let trek = open(cx);
        predicting(&trek, cx, finishing());
        trek.quiet_thread(cx);
        trek.type_text(cx, "run the zipp");
        assert_eq!(predicted(&trek, cx).await, "ing");
        let composer = cx.read(|cx| trek.root.read(cx).composer.clone());
        trek.window(cx, |window, cx| {
            composer.update(cx, |c, cx| c.compose_with_input_method("ni", window, cx))
        });
        cx.run_until_parked();
        assert_eq!(prediction(&trek, cx), None);
        settle(&trek, cx).await;
        assert_eq!(prediction(&trek, cx), None);
        assert_eq!(predictions_asked(&trek, cx), 1);
        // Tab is the input method's or the prompt's, never the prediction's.
        trek.press(cx, "tab");
        assert!(
            !trek.composer_text(cx).contains("zipping"),
            "{:?}",
            trek.composer_text(cx)
        );
    });
}

/// A card waiting for an answer comes first: Tab goes to it, and what's typed may be its
/// answer, so no prediction is shown or asked for.
#[test]
fn a_card_waiting_for_an_answer_has_no_prediction() {
    run(async |cx| {
        let trek = open(cx);
        predicting(&trek, cx, finishing());
        let id = trek.send(cx, "mock:permission");
        trek.wait_needs_you(cx, &id).await;
        trek.type_text(cx, "run the zipp");
        settle(&trek, cx).await;
        assert_eq!(prediction(&trek, cx), None);
        assert_eq!(predictions_asked(&trek, cx), 0);
    });
}

/// What Trek hides elsewhere never reaches the model: a secret in the conversation is cut
/// from what's sent, and a message with one in it is not sent for finishing at all.
#[test]
fn secrets_are_kept_from_the_model_that_predicts() {
    run(async |cx| {
        let trek = open(cx);
        let model = predicting(&trek, cx, finishing());
        // Made here, so no secret's shape is written in this file.
        let secret = format!("PASSWORD={}", "hunter2".repeat(2));
        let id = trek.send(cx, &format!("Show a short answer, the login is {secret}"));
        trek.wait_done(cx, &id, trek_core::RunState::Idle).await;
        trek.type_text(cx, "now zipp");
        assert_eq!(predicted(&trek, cx).await, "ing");
        let asked = model.asked();
        assert_eq!(asked.len(), 1);
        assert!(
            !asked[0].prompt.contains("hunter2") && asked[0].prompt.contains("[redacted]"),
            "{}",
            asked[0].prompt
        );
        // Typed into the prompt: the model isn't asked.
        trek.type_text(cx, &format!(" and log in with {secret} and zapp"));
        settle(&trek, cx).await;
        assert_eq!(prediction(&trek, cx), None);
        assert_eq!(model.asked().len(), 1);
    });
}

/// It's on by itself only where a model on the device writes it. A model server's model is
/// the user's to turn on, one that runs elsewhere is never used, and with no model at all it's
/// off whatever the setting says, with the reason for Settings.
#[test]
fn predictions_are_on_by_default_only_on_the_device() {
    use trek_app::workspace::predicting::Source;
    run(async |cx| {
        let trek = open(cx);
        trek.quiet_thread(cx);
        // No model: off, and nothing is asked.
        assert_eq!(trek.read(cx, |ws, _| ws.prediction_source()), None);
        assert!(!trek.read(cx, |ws, _| ws.predictions_on()));
        assert!(
            trek.read(cx, |ws, _| ws.predictions_off_because())
                .is_some()
        );
        trek.update(cx, |ws, cx| {
            ws.settings.general.predict_next = Some(true);
            cx.notify();
        });
        assert!(!trek.read(cx, |ws, _| ws.predictions_on()));
        trek.type_text(cx, "run the tests");
        settle(&trek, cx).await;
        assert_eq!(predictions_asked(&trek, cx), 0);

        // A server on this computer with two models, one of them hosted elsewhere.
        trek.update(cx, |ws, cx| {
            ws.settings.general.predict_next = None;
            ws.agents.push(trek_core::detect::DetectedAgent {
                agent: trek_core::AgentId::Direct("lmstudio".into()),
                name: "LM Studio".into(),
                path: None,
                version: None,
                availability: trek_core::detect::Availability::Ready,
                models: vec!["big-cloud".into(), "small:3b".into(), "other:7b".into()],
                install_hint: None,
            });
            cx.notify();
        });
        // Settings offers it, but nothing writes predictions until the user says yes.
        assert_eq!(trek.read(cx, |ws, _| ws.prediction_source()), None);
        let offer = trek.read(cx, |ws, _| ws.prediction_offer());
        assert!(
            matches!(
                &offer,
                Some(Source::Local { server, model, here: true, .. })
                    if server == "lmstudio" && model == "small:3b"
            ),
            "{offer:?}"
        );
        assert_eq!(trek.read(cx, |ws, _| ws.prediction_models()).len(), 2);
        assert!(
            !trek.read(cx, |ws, _| ws.predictions_on()),
            "the user's to turn on"
        );
        assert_eq!(trek.read(cx, |ws, _| ws.predictions_off_because()), None);
        trek.update(cx, |ws, cx| {
            ws.settings.general.predict_next = Some(true);
            ws.settings.general.predict_model = Some("lmstudio/other:7b".into());
            cx.notify();
        });
        assert!(trek.read(cx, |ws, _| ws.predictions_on()));
        assert_eq!(
            trek.read(cx, |ws, _| ws.prediction_source())
                .and_then(|s| s.key())
                .as_deref(),
            Some("lmstudio/other:7b")
        );

        // A model on the device: on unless turned off.
        trek.update(cx, |ws, cx| {
            ws.settings.general.predict_next = None;
            cx.notify();
        });
        predicting(&trek, cx, finishing());
        assert_eq!(
            trek.read(cx, |ws, _| ws.prediction_source()),
            Some(Source::OnDevice)
        );
        assert!(trek.read(cx, |ws, _| ws.predictions_on()));
        trek.type_text(cx, " and zipp");
        assert_eq!(predicted(&trek, cx).await, "ing");
        trek.update(cx, |ws, cx| {
            ws.settings.general.predict_next = Some(false);
            cx.notify();
        });
        assert_eq!(prediction(&trek, cx), None, "turned off, it goes at once");
        trek.type_text(cx, " and");
        settle(&trek, cx).await;
        assert_eq!(prediction(&trek, cx), None);
        assert_eq!(predictions_asked(&trek, cx), 1);
    });
}

/// A yes is to the model Settings named when it was given, and to nothing else. One for Apple's
/// model is none for a server; one for a server's model is none for another; and a server that
/// isn't on this computer is asked only after a yes given while the row named its address.
#[test]
fn a_yes_to_predictions_covers_only_the_model_and_address_it_named() {
    use trek_app::workspace::predicting::Source;
    run(async |cx| {
        let trek = open(cx);
        trek.quiet_thread(cx);
        in_front(&trek, cx);
        // Whatever a server is asked, a stand-in hears it, so nothing is sent anywhere.
        let server = std::sync::Arc::new(trek_predict::Scripted::new(finishing()));
        let heard = server.clone();
        // On before, for Apple's model (`Some(true)`, no model named), which isn't ready now:
        // Apple Intelligence off, its model downloading, or not looked at yet. Ollama runs, but
        // `OLLAMA_HOST` points at another machine.
        trek.update(cx, |ws, cx| {
            ws.settings.general.predict_next = Some(true);
            ws.predicting.server_stand_in = Some(heard);
            ws.predicting
                .served_at
                .insert("ollama".into(), "http://192.0.2.10:11434/v1".into());
            ws.agents.push(trek_core::detect::DetectedAgent {
                agent: trek_core::AgentId::Direct("ollama".into()),
                name: "Ollama".into(),
                path: None,
                version: None,
                availability: trek_core::detect::Availability::Ready,
                models: vec!["small:3b".into()],
                install_hint: None,
            });
            cx.notify();
        });
        assert_eq!(trek.read(cx, |ws, _| ws.prediction_source()), None);
        assert!(trek.read(cx, |ws, _| ws.predictor()).is_none());
        trek.type_text(cx, "run the tests");
        settle(&trek, cx).await;
        assert_eq!(prediction(&trek, cx), None);
        assert_eq!(predictions_asked(&trek, cx), 0);
        assert!(
            server.asked().is_empty(),
            "nothing went to the other machine"
        );

        // The model named, but not the address: still nothing.
        trek.update(cx, |ws, cx| {
            ws.settings.general.predict_model = Some("ollama/small:3b".into());
            cx.notify();
        });
        trek.type_text(cx, " again");
        settle(&trek, cx).await;
        assert_eq!(predictions_asked(&trek, cx), 0);
        assert!(server.asked().is_empty());

        // Settings names the address; turning the switch on there is the yes.
        let offer = trek.read(cx, |ws, _| ws.prediction_offer());
        assert_eq!(
            offer.as_ref().and_then(Source::elsewhere).as_deref(),
            Some("192.0.2.10:11434")
        );
        trek.update(cx, |ws, cx| {
            ws.set_predictions(false, cx);
            ws.set_predictions(true, cx);
        });
        assert_eq!(
            trek.read(cx, |ws, _| ws.settings.general.predict_at.clone())
                .as_deref(),
            Some("192.0.2.10:11434")
        );
        trek.type_text(cx, " now zipp");
        assert_eq!(predicted(&trek, cx).await, "ing");
        assert_eq!(server.asked().len(), 1);

        // Ollama moves to another address: that one had no yes.
        trek.update(cx, |ws, cx| {
            ws.predicting
                .served_at
                .insert("ollama".into(), "http://192.0.2.99:11434/v1".into());
            ws.forget_predictor();
            cx.notify();
        });
        assert_eq!(trek.read(cx, |ws, _| ws.prediction_source()), None);

        // The chosen server stops and another runs on this computer: no falling back to it.
        trek.update(cx, |ws, cx| {
            ws.predicting.served_at.clear();
            ws.settings.general.predict_model = Some("lmstudio/other:7b".into());
            ws.agents.push(trek_core::detect::DetectedAgent {
                agent: trek_core::AgentId::Direct("lmstudio".into()),
                name: "LM Studio".into(),
                path: None,
                version: None,
                availability: trek_core::detect::Availability::Ready,
                models: vec!["other:7b".into()],
                install_hint: None,
            });
            cx.notify();
        });
        assert!(trek.read(cx, |ws, _| ws.predictions_on()));
        trek.update(cx, |ws, cx| {
            ws.agents
                .retain(|a| a.agent != trek_core::AgentId::Direct("lmstudio".into()));
            cx.notify();
        });
        assert_eq!(trek.read(cx, |ws, _| ws.prediction_source()), None);

        // Picking a model with the switch showing off is no yes either.
        trek.update(cx, |ws, cx| {
            ws.settings.general.predict_model = None;
            ws.choose_prediction_model("ollama/small:3b", cx);
        });
        assert_eq!(
            trek.read(cx, |ws, _| ws.settings.general.predict_next),
            None
        );
        assert_eq!(trek.read(cx, |ws, _| ws.prediction_source()), None);
        let asked = server.asked().len();
        trek.type_text(cx, " twice");
        settle(&trek, cx).await;
        assert_eq!(server.asked().len(), asked);
    });
}

/// A model is asked only while someone is at the prompt. A word left half typed with Trek
/// behind other windows asks nothing; coming back to it asks then.
#[test]
fn nothing_is_predicted_while_the_window_is_in_the_background() {
    run(async |cx| {
        let trek = open(cx);
        let model = predicting(&trek, cx, finishing());
        let id = trek.send(cx, "Show a short answer");
        trek.wait_done(cx, &id, trek_core::RunState::Idle).await;
        gpui_kit::VisualTestContext::from_window(trek.window, cx).deactivate_window();
        trek.type_text(cx, "now zipp");
        settle(&trek, cx).await;
        assert_eq!(prediction(&trek, cx), None);
        assert_eq!(predictions_asked(&trek, cx), 0);
        assert!(model.asked().is_empty());

        in_front(&trek, cx);
        assert_eq!(predicted(&trek, cx).await, "ing");
        assert_eq!(predictions_asked(&trek, cx), 1);
    });
}

/// A request the model gave up for a newer one (another pane's, say) is no answer: it isn't
/// kept as "nothing to show", so the same prompt, looked at again, is asked again and gets its
/// prediction. It isn't asked again by itself, so two prompts can't take turns cancelling.
#[test]
fn a_cancelled_prediction_is_asked_again() {
    run(async |cx| {
        let trek = open(cx);
        let first = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
        let model = std::sync::Arc::new(trek_predict::Scripted::answering(move |asked| {
            if first.swap(false, std::sync::atomic::Ordering::SeqCst) {
                return Err(trek_predict::Failure::Cancelled);
            }
            Ok(finishing()(asked).unwrap_or_default())
        }));
        let stand_in = model.clone();
        trek.update(cx, |ws, cx| {
            ws.predicting.stand_in = Some(stand_in);
            cx.notify();
        });
        in_front(&trek, cx);
        trek.quiet_thread(cx);
        trek.type_text(cx, "run the zipp");
        settle(&trek, cx).await;
        assert_eq!(predictions_asked(&trek, cx), 1);
        assert_eq!(prediction(&trek, cx), None);
        // Looked at again (the window comes back to the front): asked again, and answered.
        gpui_kit::VisualTestContext::from_window(trek.window, cx).deactivate_window();
        in_front(&trek, cx);
        assert_eq!(predicted(&trek, cx).await, "ing");
        assert_eq!(predictions_asked(&trek, cx), 2);
    });
}

/// Settings › General says what the feature does and where it's written, and with no model,
/// why it's off: in plain words, promising nothing.
#[test]
fn settings_say_where_predictions_are_written_or_why_not() {
    use trek_app::settings_view::shown;
    use trek_app::workspace::SettingsPage;
    run(async |cx| {
        let trek = open(cx);
        let said = |trek: &Trek, cx: &mut gpui_kit::TestAppContext| {
            trek.render(cx);
            shown::take();
            trek.render(cx);
            let said = shown::take();
            let at = said
                .iter()
                .position(|line| line == "Predict what I'm typing")
                .expect("the row");
            said[at + 1].clone()
        };
        trek.update(cx, |ws, cx| {
            ws.navigate(Route::Settings(SettingsPage::General), cx)
        });
        let off = said(&trek, cx);
        assert!(off.contains("Tab or "), "{off}");
        assert!(off.contains("none can yet"), "{off}");
        assert!(off.contains("Ollama, LM Studio or llama.cpp"), "{off}");
        for excuse in ["coming soon", "not included", "not yet available", "sorry"] {
            assert!(!off.to_lowercase().contains(excuse), "{off}");
        }
        assert!(!trek.visible(cx, "predict-model"));

        predicting(&trek, cx, finishing());
        let on = said(&trek, cx);
        assert!(on.contains("Apple's on-device model writes it"), "{on}");
        assert!(on.contains("nothing leaves"), "{on}");
    });
}
