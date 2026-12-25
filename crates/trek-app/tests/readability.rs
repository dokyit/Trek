//! How answers read: markdown in both themes (reasoning included), project colours on folders,
//! the user's own words selectable as the answers are, the right button's menu on a selection or a link,
//! and trail words where an agent is at work.

mod common;

use common::{Trek, open, run};
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{TestAppContext, px};
use trek_agents::AgentEvent;
use trek_app::workspace::{PanelTool, Route};
use trek_core::RunState;
use trek_core::settings::ThemeChoice;
use trek_core::store::Item;

const THOUGHT: &str = "**Mapping the startup path**\n\nThe flags come first, in `src/cli.rs`, so a *bad flag* never opens a window.";

const ANSWER: &str = "## How the app starts\n\nStartup lives in `src/main.rs`. It **parses the flags**, then **loads the settings**.\n\n### Settings\n\n- **Flags** come from `src/cli.rs`.\n  - Unknown ones are an error.\n- The folder `src/` holds it all.\n\n| Setting | Default |\n| --- | --- |\n| `theme` | `night` |\n\n```rust\nfn main() {}\n```\n\nSee [the spec](https://toml.io).";

/// A finished turn in a fresh thread: a thought, then `ANSWER`. Returns the thread.
fn answered(trek: &Trek, cx: &mut TestAppContext) -> String {
    std::fs::create_dir_all(trek.project.join("src")).unwrap();
    for f in ["main.rs", "cli.rs"] {
        std::fs::write(trek.project.join("src").join(f), "// startup\n").unwrap();
    }
    let id = trek.quiet_thread(cx);
    let events = vec![
        AgentEvent::ReasoningDelta(THOUGHT.into()),
        AgentEvent::TextDelta(ANSWER.into()),
        AgentEvent::TextDone(ANSWER.into()),
        AgentEvent::TurnComplete { error: None },
    ];
    trek.update(cx, |ws, cx| ws.apply_events(&id, events, cx));
    trek.render(cx);
    id
}

#[test]
fn answers_and_reasoning_render_as_markdown_in_both_themes() {
    run(async |cx| {
        let trek = open(cx);
        let id = answered(&trek, cx);
        let answer = trek.item_ix(cx, &id, |i| matches!(i, Item::Assistant { .. }));
        let thought = trek.item_ix(cx, &id, |i| matches!(i, Item::Reasoning { .. }));
        for choice in [ThemeChoice::Night, ThemeChoice::Paper] {
            cx.update(|cx| trek_app::apply_theme(choice, None, cx));
            trek.render(cx);
            assert!(trek.visible(cx, ("answer", answer)), "{choice:?}");
            // Its path chips: a file, and a folder (tinted with the project's colour).
            assert!(trek.visible(cx, "path-src/main.rs"), "{choice:?}");
            assert!(trek.visible(cx, "path-src/"), "{choice:?}");
        }
        // The thought folds into a group; opened (a lone thought opens with it), it's markdown
        // too: its own document with the agent's text as written, not plain text.
        assert!(trek.drawn_markdown(cx).iter().all(|(ix, _)| *ix != thought));
        trek.click(cx, ("tool-group", thought));
        trek.render(cx);
        assert!(trek.visible(cx, ("reasoning", thought)));
        let docs = trek.drawn_markdown(cx);
        assert!(
            docs.iter()
                .any(|(ix, text)| *ix == thought && text == THOUGHT),
            "{docs:?}"
        );
        assert!(
            docs.iter()
                .any(|(ix, text)| *ix == answer && text == ANSWER)
        );
        // In Paper too.
        cx.update(|cx| trek_app::apply_theme(ThemeChoice::Paper, None, cx));
        trek.render(cx);
        assert!(trek.visible(cx, ("reasoning", thought)));
    });
}

/// Presses `button` at `from` and lets it go at `to`, dragging between them.
fn press(
    trek: &Trek,
    cx: &mut TestAppContext,
    button: gpui_kit::MouseButton,
    from: gpui_kit::Point<gpui_kit::Pixels>,
    to: gpui_kit::Point<gpui_kit::Pixels>,
) {
    use gpui_kit::{MouseDownEvent, MouseMoveEvent, MouseUpEvent, PlatformInput};
    trek.window(cx, |window, cx| {
        let modifiers = Default::default();
        for input in [
            PlatformInput::MouseDown(MouseDownEvent {
                button,
                position: from,
                modifiers,
                click_count: 1,
                first_mouse: false,
            }),
            PlatformInput::MouseMove(MouseMoveEvent {
                position: to,
                pressed_button: Some(button),
                modifiers,
            }),
            PlatformInput::MouseUp(MouseUpEvent {
                button,
                position: to,
                modifiers,
                click_count: 1,
            }),
        ] {
            window.dispatch_event(input, cx);
        }
    });
    trek.render(cx);
}

/// Selects the whole text of the thread's message, which it returns with where it lies.
fn select_message(
    trek: &Trek,
    cx: &mut TestAppContext,
    id: &str,
) -> (String, gpui_kit::Bounds<gpui_kit::Pixels>) {
    let ix = trek.item_ix(cx, id, |i| matches!(i, Item::User { .. }));
    let text = trek
        .bounds(cx, ("user-text", ix))
        .expect("the message's text");
    let y = text.origin.y + text.size.height / 2.;
    press(
        trek,
        cx,
        gpui_kit::MouseButton::Left,
        gpui_kit::point(text.left() + px(1.), y),
        gpui_kit::point(text.right() - px(1.), y),
    );
    let selected = trek.window(cx, |window, cx| {
        gpui_kit::base::TextSelection::selected_text(window, cx)
    });
    (selected, text)
}

#[test]
fn the_users_own_words_can_be_selected_as_answers_can() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.send(cx, "mock:say Done.");
        trek.wait_done(cx, &id, RunState::Idle).await;
        trek.render(cx);

        // The selection shows as the drag goes, before the button is up: the transcript draws
        // again (the test platform draws as soon as anything is dirty).
        use gpui_kit::{MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PlatformInput};
        let ix = trek.item_ix(cx, &id, |i| matches!(i, Item::User { .. }));
        let text = trek
            .bounds(cx, ("user-text", ix))
            .expect("the message's text");
        let y = text.origin.y + text.size.height / 2.;
        let (from, to) = (
            gpui_kit::point(text.left() + px(1.), y),
            gpui_kit::point(text.right() - px(1.), y),
        );
        let modifiers = Default::default();
        trek.window(cx, |window, cx| {
            window.dispatch_event(
                PlatformInput::MouseDown(MouseDownEvent {
                    button: MouseButton::Left,
                    position: from,
                    modifiers,
                    click_count: 1,
                    first_mouse: false,
                }),
                cx,
            );
        });
        cx.run_until_parked();
        trek_app::test_support::take_renders();
        trek.window(cx, |window, cx| {
            window.dispatch_event(
                PlatformInput::MouseMove(MouseMoveEvent {
                    position: to,
                    pressed_button: Some(MouseButton::Left),
                    modifiers,
                }),
                cx,
            );
        });
        cx.run_until_parked();
        assert!(!trek.visible(cx, "selection-actions"));
        let renders = trek_app::test_support::take_renders();
        assert!(
            renders.get("ThreadView").is_some_and(|n| *n > 0),
            "the drag left the transcript as it was: {renders:?}"
        );
        trek.window(cx, |window, cx| {
            window.dispatch_event(
                PlatformInput::MouseUp(MouseUpEvent {
                    button: MouseButton::Left,
                    position: to,
                    modifiers,
                    click_count: 1,
                }),
                cx,
            );
        });

        assert_eq!(select_message(&trek, cx, &id).0, "mock:say Done.");
    });
}

#[test]
fn the_copy_key_copies_the_users_words_selected_from_the_composer() {
    run(async |cx| {
        let trek = open(cx);
        let said = "mock:say Done.";
        let id = trek.send(cx, said);
        trek.wait_done(cx, &id, RunState::Idle).await;
        trek.render(cx);
        let draft = "half a thought";
        trek.type_text(cx, draft);
        trek.press(cx, "secondary-a");
        trek.press(cx, "secondary-c");
        assert_eq!(
            cx.read_from_clipboard().and_then(|c| c.text()).as_deref(),
            Some(draft)
        );
        // Leave the composer focused with no selection.
        trek.press(cx, "right");

        assert_eq!(select_message(&trek, cx, &id).0, said);
        assert!(trek.visible(cx, "selection-actions"));
        trek.press(cx, "secondary-c");
        assert_eq!(
            cx.read_from_clipboard().and_then(|c| c.text()).as_deref(),
            Some(said)
        );
    });
}

#[test]
fn the_right_button_copies_a_selection_or_a_link_and_opens_none() {
    run(async |cx| {
        let trek = open(cx);
        let said = "mock:say [the spec](https://toml.io)";
        let id = trek.send(cx, said);
        trek.wait_done(cx, &id, RunState::Idle).await;
        trek.render(cx);
        let right = gpui_kit::MouseButton::Right;

        // On words with nothing selected: no menu.
        let ix = trek.item_ix(cx, &id, |i| matches!(i, Item::User { .. }));
        let words = trek
            .bounds(cx, ("user-text", ix))
            .expect("the message's text");
        press(&trek, cx, right, words.center(), words.center());
        assert!(!trek.visible(cx, "popup-menu"));

        // On the answer's link: "Copy link", which copies its address, and the link stays shut.
        let answer = trek.item_ix(cx, &id, |i| matches!(i, Item::Assistant { .. }));
        let link = trek
            .bounds(cx, ("answer-text", answer))
            .expect("the answer's text");
        let on_link = gpui_kit::point(link.left() + px(4.), link.origin.y + link.size.height / 2.);
        press(&trek, cx, right, on_link, on_link);
        assert!(trek.visible(cx, "popup-menu"));
        assert_eq!(cx.opened_url(), None);
        trek.window(cx, |window, cx| {
            window.within("popup-menu").click(0usize, cx)
        });
        cx.run_until_parked();
        assert_eq!(
            cx.read_from_clipboard().and_then(|c| c.text()).as_deref(),
            Some("https://toml.io")
        );
        trek.render(cx);
        // The left button still opens it.
        press(&trek, cx, gpui_kit::MouseButton::Left, on_link, on_link);
        assert_eq!(cx.opened_url().as_deref(), Some("https://toml.io"));

        // On selected text: "Copy", which copies it.
        let (selected, text) = select_message(&trek, cx, &id);
        assert_eq!(selected, said);
        assert!(trek.visible(cx, "quote-add"));
        press(&trek, cx, right, text.center(), text.center());
        assert!(!trek.visible(cx, "selection-actions"));
        assert!(trek.visible(cx, "popup-menu"));
        trek.window(cx, |window, cx| {
            window.within("popup-menu").click(0usize, cx)
        });
        cx.run_until_parked();
        assert_eq!(
            cx.read_from_clipboard().and_then(|c| c.text()).as_deref(),
            Some(said)
        );
    });
}

#[test]
fn a_project_has_one_colour_wherever_its_folders_show() {
    run(async |cx| {
        let trek = open(cx);
        let id = answered(&trek, cx);
        let project = trek.project.clone();
        let tints = |trek: &Trek, cx: &mut TestAppContext| {
            trek.read(cx, |ws, cx| {
                let t = ws.thread(&id).expect("thread");
                (
                    ws.thread_project_tint(t, cx),
                    ws.current_project_tint(cx),
                    ws.project_tint_at(&project, cx),
                )
            })
        };
        // Before one's chosen: the colour its name picks, the same for the thread, the screen
        // it's on and the folder.
        let name = project.file_name().unwrap().to_string_lossy().into_owned();
        let dark = cx.read(|cx| gpui_kit::component::ActiveTheme::theme(cx).mode.is_dark());
        let auto = trek_app::ui::project_ink(trek_app::ui::project_hue(&name, None), dark);
        assert_eq!(tints(&trek, cx), (Some(auto), Some(auto), Some(auto)));

        // Chosen in the project's settings: a swatch per colour, and every place follows.
        let pid = trek
            .read(cx, |ws, _| {
                ws.projects
                    .iter()
                    .find(|p| p.path == project)
                    .map(|p| p.id.clone())
            })
            .expect("project");
        trek.update(cx, |ws, cx| ws.open_project_settings(Some(pid), cx));
        trek.render(cx);
        assert!(trek.visible(cx, "project-color-auto"));
        trek.click(cx, "project-color-222");
        assert_eq!(
            trek.read(cx, |ws, _| ws.project_look(&project).color),
            Some(222)
        );
        trek.update(cx, |ws, cx| ws.navigate(Route::Thread(id.clone()), cx));
        trek.render(cx);
        let blue = trek_app::ui::project_ink(222. / 360., dark);
        assert_eq!(tints(&trek, cx), (Some(blue), Some(blue), Some(blue)));
        // Paper: the same hue, in Paper's ink.
        cx.update(|cx| trek_app::apply_theme(ThemeChoice::Paper, None, cx));
        trek.render(cx);
        let paper = trek_app::ui::project_ink(222. / 360., false);
        assert_eq!(tints(&trek, cx).0, Some(paper));
        assert!(trek.visible(cx, "path-src/"));
        // Automatic again: the name's colour, in Paper's.
        trek.update(cx, |ws, cx| {
            ws.update_project_prefs(&project, |p| p.color = None, cx)
        });
        let named = trek_app::ui::project_ink(trek_app::ui::project_hue(&name, None), false);
        assert_eq!(tints(&trek, cx).0, Some(named));
        // A draft in the project (its folder chip in the composer) shows it too.
        trek.update(cx, |ws, cx| {
            ws.navigate(
                Route::Draft {
                    project: Some(project.clone()),
                },
                cx,
            )
        });
        assert_eq!(tints(&trek, cx).1, Some(named));
        assert!(
            trek.read(cx, |ws, _| !ws
                .settings
                .projects
                .contains_key(&project.display().to_string())),
            "nothing left to keep"
        );
    });
}

#[test]
fn the_side_chat_is_the_ai_side_bar_on_its_own_tabs() {
    run(async |cx| {
        let trek = open(cx);
        let panel = cx.read(|cx| trek.root.read(cx).right_panel.clone());
        trek.window(cx, |window, cx| {
            panel.update(cx, |p, cx| p.open_tool(PanelTool::SideChat, window, cx))
        });
        trek.render(cx);
        // A new chat first: the AI side bar's, in the side chat's words.
        assert!(trek.visible(cx, "ai-draft"));
        trek.click(cx, "ai-input");
        trek.type_live(cx, "Explain the startup");
        trek.press_live(cx, "enter");
        let side = |ws: &trek_app::workspace::Workspace| {
            ws.threads
                .iter()
                .find(|t| t.side_of.is_some())
                .map(|t| t.id.clone())
        };
        trek.wait(cx, "the side chat's answer", |ws| {
            side(ws).is_some_and(|id| {
                !ws.turn_running(&id)
                    && ws.live.get(&id).is_some_and(|l| {
                        l.items
                            .iter()
                            .any(|i| matches!(i, Item::Assistant { text } if !text.is_empty()))
                    })
            })
        })
        .await;
        let id = trek.read(cx, |ws, _| side(ws)).unwrap();
        trek.read(cx, |ws, _| {
            // Its own tab, not the editor's; named for what was asked; off the sidebar.
            assert_eq!(ws.side_chat.active_thread(), Some(id.as_str()));
            assert!(ws.ide_chat.is_draft());
            assert_ne!(ws.thread(&id).unwrap().title, "Side chat");
            assert!(
                ws.sections()
                    .iter()
                    .all(|(_, list)| list.iter().all(|t| t.id != id))
            );
        });
        trek.render(cx);
        // Copilot Chat's layout: the request under "You", the answer under its agent.
        assert!((0..20usize).any(|n| trek.visible(cx, ("ai-user", n))));
        assert!((0..20usize).any(|n| trek.visible(cx, ("ai-speaker", n))));
        // + is a new side chat; the first stays a tab.
        trek.click(cx, "ai-new-chat");
        trek.render(cx);
        trek.read(cx, |ws, _| {
            assert!(ws.side_chat.is_draft());
            assert_eq!(ws.side_chat.tabs.len(), 2);
        });
        assert!(trek.visible(cx, "ai-draft"));
    });
}

#[test]
fn a_side_chat_that_asks_to_run_something_shows_the_card_and_goes_on_once_allowed() {
    run(async |cx| {
        let trek = open(cx);
        let panel = cx.read(|cx| trek.root.read(cx).right_panel.clone());
        trek.window(cx, |window, cx| {
            panel.update(cx, |p, cx| p.open_tool(PanelTool::SideChat, window, cx))
        });
        trek.click(cx, "ai-input");
        trek.type_live(cx, "mock:permission");
        trek.press_live(cx, "enter");
        let side = |ws: &trek_app::workspace::Workspace| {
            ws.threads
                .iter()
                .find(|t| t.side_of.is_some())
                .map(|t| t.id.clone())
        };
        trek.wait(cx, "the side chat to ask", |ws| {
            side(ws).is_some_and(|id| ws.live.get(&id).is_some_and(|l| !l.permissions.is_empty()))
        })
        .await;
        let id = trek.read(cx, |ws, _| side(ws)).unwrap();
        trek.render(cx);
        // What it waits for, with Allow: not a working line that never ends.
        assert!(trek.visible(cx, "ai-approval"));
        assert!(trek.visible(cx, "ai-allow"));
        assert!(!trek.visible(cx, "ai-working"));
        trek.click(cx, "ai-allow");
        trek.wait(cx, "the side chat to carry on and finish", |ws| {
            !ws.turn_running(&id) && ws.live.get(&id).is_some_and(|l| l.permissions.is_empty())
        })
        .await;
        trek.render(cx);
        assert!(!trek.visible(cx, "ai-approval"));
        assert_ne!(trek.run_state(cx, &id), trek_core::RunState::NeedsYou);
    });
}

#[test]
fn a_side_chat_at_work_says_a_trail_word() {
    run(async |cx| {
        let trek = open(cx);
        let panel = cx.read(|cx| trek.root.read(cx).right_panel.clone());
        trek.window(cx, |window, cx| {
            panel.update(cx, |p, cx| p.open_tool(PanelTool::SideChat, window, cx))
        });
        trek.click(cx, "ai-input");
        trek.type_live(cx, "mock:long 8s");
        trek.press_live(cx, "enter");
        let side = |ws: &trek_app::workspace::Workspace| {
            ws.threads
                .iter()
                .find(|t| t.side_of.is_some())
                .map(|t| t.id.clone())
        };
        trek.wait(cx, "the side chat to start", |ws| {
            side(ws).is_some_and(|id| ws.live.get(&id).is_some_and(|l| l.turn_started.is_some()))
        })
        .await;
        trek.render(cx);
        assert!(
            trek.visible(cx, "ai-working"),
            "a trail word while it works"
        );
        let id = trek.read(cx, |ws, _| side(ws)).unwrap();
        trek.wait(cx, "the side chat to finish", |ws| !ws.turn_running(&id))
            .await;
        trek.render(cx);
        assert!(!trek.visible(cx, "ai-working"));
        // Its answer reads as the transcript's do (Trek's markdown, path chips).
        assert!(
            trek.read(cx, |ws, _| ws.live[&id].items.iter().any(
                |i| matches!(i, Item::Assistant { text } if !text.is_empty())
            )),
            "an answer"
        );
        assert!((0..60usize).any(|n| trek.visible(cx, ("ai-answer", n))));
    });
}

/// A thread whose answer is a long paragraph, many turns deep (so the transcript scrolls).
fn long_answers(trek: &Trek, cx: &mut TestAppContext) -> (String, usize) {
    let id = trek.quiet_thread(cx);
    let para = "Startup lives in main.rs. It does three things, in order: it parses the flags, it loads the settings, and then it opens the window. The settings file is read once and watched for changes, so editing it while Trek runs applies the new values without a restart. ".repeat(3);
    for n in 0..6 {
        let text = format!("Answer {n}. {para}");
        let events = vec![
            AgentEvent::TextDelta(text.clone()),
            AgentEvent::TextDone(text),
            AgentEvent::TurnComplete { error: None },
        ];
        trek.update(cx, |ws, cx| ws.apply_events(&id, events, cx));
    }
    trek.render(cx);
    let last = trek
        .read(cx, |ws, _| {
            ws.live[&id]
                .items
                .iter()
                .rposition(|i| matches!(i, Item::Assistant { .. }))
        })
        .unwrap();
    (id, last)
}

#[test]
fn prose_uses_the_whole_column_and_the_column_grows_with_the_window() {
    run(async |cx| {
        let trek = open(cx);
        // A big window: the column at its widest, the prose across all of it, the composer and
        // the transcript on one edge.
        cx.simulate_window_resize(trek.window, gpui_kit::size(px(1900.), px(1000.)));
        let (_, last) = long_answers(&trek, cx);
        let column = trek.read(cx, |ws, _| ws.column());
        assert_eq!(column, px(870.));
        let text = trek.bounds(cx, ("answer-text", last)).expect("the answer");
        assert!((text.size.width - column).abs() < px(1.), "{text:?}");
        let composer = trek.bounds(cx, "send").expect("composer");
        assert!(
            composer.right() <= text.right() + px(16.)
                && composer.right() >= text.right() - px(16.),
            "{composer:?} vs {text:?}"
        );
        // A larger text size widens it in step.
        trek.update(cx, |ws, cx| {
            ws.settings.appearance.transcript_font_size = 17.5;
            ws.save_settings(cx);
        });
        trek.render(cx);
        let wider = trek.bounds(cx, ("answer-text", last)).expect("the answer");
        assert!(
            (wider.size.width - px(17.5 * trek_app::md::COLUMN)).abs() < px(1.),
            "{wider:?}"
        );
        // A small window: the column takes what's left, with room at the sides.
        cx.simulate_window_resize(trek.window, gpui_kit::size(px(900.), px(800.)));
        trek.render(cx);
        let narrow = trek.bounds(cx, ("answer-text", last)).expect("the answer");
        assert!(narrow.size.width < px(870.));
        let view = trek.bounds(cx, ("answer", last)).expect("the row");
        // (The row itself sits in the scroller's own inset.)
        let (left, right) = (narrow.left() - view.left(), view.right() - narrow.right());
        assert!(
            left >= px(20.) && (left - right).abs() < px(1.),
            "{narrow:?} in {view:?}"
        );
    });
}

#[test]
fn the_last_line_clears_the_composer_and_jump_to_latest_sits_below_the_text() {
    run(async |cx| {
        let trek = open(cx);
        let (_, last) = long_answers(&trek, cx);
        // At the live edge: the last answer ends clear above the composer, and no jump button.
        let text = trek.bounds(cx, ("answer-text", last)).expect("the answer");
        let composer = trek.bounds(cx, "send").expect("composer");
        assert!(
            text.bottom() < composer.top() - px(40.),
            "{text:?} vs {composer:?}"
        );
        assert!(!trek.visible(cx, "jump-to-latest"));
        // Scrolled up a little: the band shows in the room under the transcript's last row (the
        // turn's footer), where it had ended, not over it.
        let view = trek.thread_view(cx);
        let end = cx
            .read(|cx| view.read(cx).tail.get())
            .expect("the transcript's end is on screen");
        let row = trek.bounds(cx, ("answer", last)).expect("the row");
        let wheel = gpui_kit::ScrollWheelEvent {
            position: gpui_kit::point(row.center().x, row.top() + px(10.)),
            delta: gpui_kit::ScrollDelta::Pixels(gpui_kit::point(px(0.), px(1.))),
            ..Default::default()
        };
        trek.window(cx, |window, cx| {
            _ = window.dispatch_event(gpui_kit::InputEvent::to_platform_input(wheel), cx)
        });
        trek.render(cx);
        assert!(trek.visible(cx, "jump-to-latest"), "a little way up");
        let band = trek.bounds(cx, "transcript-foot").expect("the band");
        assert!(
            end <= band.top() + px(0.5),
            "the last row ended at {end:?}, over {band:?}"
        );
        // Scrolled up: the button shows in the band at the transcript's foot, under every line
        // still drawn above it.
        let view = trek.thread_view(cx);
        view.update(cx, |v, cx| v.scroll_to_top(cx));
        trek.render(cx);
        let jump = trek.bounds(cx, "jump-to-latest").expect("jump to latest");
        // It sits in the band's solid part, under the fade the text above melts into: no line
        // runs behind it.
        let band = trek.bounds(cx, "transcript-foot").expect("the band");
        assert!(
            jump.top() >= band.top() + px(trek_app::thread_view::JUMP_FADE)
                && jump.bottom() <= band.bottom(),
            "{jump:?} in {band:?}"
        );
        assert!(
            jump.bottom() <= composer.top() - px(16.),
            "in the transcript, above the working bar and composer"
        );
        // Back down.
        trek.click(cx, "jump-to-latest");
        trek.render(cx);
        assert!(!trek.visible(cx, "jump-to-latest"));
    });
}

#[test]
fn sending_scrolls_to_the_end() {
    run(async |cx| {
        let trek = open(cx);
        let (id, _) = long_answers(&trek, cx);
        let view = trek.thread_view(cx);
        view.update(cx, |v, cx| v.scroll_to_top(cx));
        trek.render(cx);
        assert!(trek.visible(cx, "jump-to-latest"));
        trek.type_text(cx, "and then?");
        trek.press(cx, "enter");
        trek.wait_done(cx, &id, trek_core::RunState::Idle).await;
        trek.render(cx);
        assert!(!trek.visible(cx, "jump-to-latest"));
        let sent = trek.item_ix(
            cx,
            &id,
            |i| matches!(i, Item::User { text, .. } if text == "and then?"),
        );
        assert!(trek.visible(cx, ("user-msg", sent)));
    });
}

#[test]
fn sending_during_a_turn_keeps_the_place() {
    run(async |cx| {
        let trek = open(cx);
        let (id, _) = long_answers(&trek, cx);
        // A turn under way: it waits.
        trek.send(cx, "mock:wait 600s");
        let tid = id.clone();
        trek.wait(cx, "the turn to run", move |ws| ws.turn_running(&tid))
            .await;
        let view = trek.thread_view(cx);
        view.update(cx, |v, cx| v.scroll_to_top(cx));
        trek.render(cx);
        let first = trek.item_ix(cx, &id, |i| matches!(i, Item::Assistant { .. }));
        assert!(trek.visible(cx, ("answer", first)));
        assert!(trek.visible(cx, "jump-to-latest"));
        trek.type_text(cx, "and then?");
        trek.press(cx, "enter");
        trek.render(cx);
        assert!(trek.visible(cx, ("answer", first)), "still reading it");
        assert!(trek.visible(cx, "jump-to-latest"));
    });
}

#[test]
fn a_thread_window_redraws_its_folders_in_a_new_colour() {
    run(async |cx| {
        let trek = open(cx);
        let id = answered(&trek, cx);
        let own = trek.open_thread_window(cx, &id);
        assert!(trek.visible_in(cx, own, "path-src/"));
        // The main window moves on, so only the thread window shows the thread.
        trek.update(cx, |ws, cx| ws.navigate(Route::Draft { project: None }, cx));
        trek.render(cx);
        trek_app::test_support::take_renders();
        let project = trek.project.clone();
        // A colour across the wheel from the one it has: a project's own comes from its name's
        // hash, and a fixed pick (135) is already the colour of "project-912" and a few others.
        let name = project.file_name().unwrap().to_string_lossy().into_owned();
        let now = (trek_app::ui::project_hue(&name, None) * 360.).round() as u16;
        trek.update(cx, |ws, cx| {
            ws.update_project_prefs(&project, |p| p.color = Some((now + 180) % 360), cx)
        });
        cx.run_until_parked();
        assert!(
            trek_app::test_support::take_renders()
                .get("ThreadView")
                .is_some_and(|n| *n > 0),
            "its transcript redrew for the colour"
        );
    });
}

/// Beside the tools the bar can reach past the pane: its buttons answer there too.
#[test]
fn selection_actions_answer_where_the_bar_reaches_past_the_pane() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.send(cx, "hi");
        trek.wait_done(cx, &id, RunState::Idle).await;
        let panel = cx.read(|cx| trek.root.read(cx).right_panel.clone());
        trek.window(cx, |window, cx| {
            panel.update(cx, |p, cx| p.open_tool(PanelTool::SideChat, window, cx))
        });
        trek.render(cx);
        select_message(&trek, cx, &id);
        let bar = trek.bounds(cx, "selection-actions").unwrap();
        let pane = trek.bounds(cx, "transcript-scroll").unwrap();
        let at = gpui_kit::point(bar.right() - px(12.), bar.center().y);
        assert!(at.x > pane.right(), "{bar:?} in {pane:?}");
        press(&trek, cx, gpui_kit::MouseButton::Left, at, at);
        assert!(trek.visible(cx, ("draft-quote", 0usize)));
        assert!(!trek.visible(cx, "selection-actions"));
    });
}

#[test]
fn selection_actions_leave_the_draft_free_and_undo_restores_the_removed_quote() {
    run(async |cx| {
        let trek = open(cx);
        let said = "mock:say Along the trail.";
        let id = trek.send(cx, said);
        trek.wait_done(cx, &id, RunState::Idle).await;
        trek.render(cx);
        trek.type_text(cx, "Which trail?");
        let (_, words) = select_message(&trek, cx, &id);
        let bar = trek.bounds(cx, "selection-actions").unwrap();
        assert!(bar.bottom() <= words.top() || bar.top() >= words.bottom());
        trek.press(cx, "escape");
        assert!(!trek.visible(cx, "selection-actions"));
        for i in 0..2usize {
            select_message(&trek, cx, &id);
            trek.click(cx, "quote-add");
            assert!(trek.visible(cx, ("draft-quote", i)));
            assert!(!trek.visible(cx, "selection-actions"));
        }
        trek.click(cx, ("remove-quote", 0usize));
        assert!(!trek.visible(cx, ("draft-quote", 1usize)));
        trek.press(cx, "secondary-z");
        assert!(trek.visible(cx, ("draft-quote", 1usize)));
        assert_eq!(trek.composer_text(cx), "Which trail?");
        trek.press(cx, "enter");
        trek.wait_done(cx, &id, RunState::Idle).await;
        trek.render(cx);
        let expected =
            format!("<conversation-quote>\n>From: user\n> {said}\n</conversation-quote>\n\n");
        let sent = format!("{expected}{expected}Which trail?");
        let ix = trek.item_ix(
            cx,
            &id,
            |i| matches!(i, Item::User {text, ..} if *text == sent),
        );
        assert!(trek.visible(cx, ("sent-quote", ix * 1000)));
        assert!(!trek.visible(cx, ("draft-quote", 0usize)));
    });
}

#[test]
fn double_click_stays_quiet_and_extending_by_keyboard_offers_the_selected_words() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.send(cx, "mock:say Find the winding trail here.");
        trek.wait_done(cx, &id, RunState::Idle).await;
        trek.render(cx);
        let ix = trek.item_ix(cx, &id, |i| matches!(i, Item::User { .. }));
        trek.window(cx, |window, cx| window.double_click(("user-text", ix), cx));
        trek.render(cx);
        assert!(!trek.visible(cx, "selection-actions"));
        trek.press(cx, "shift-right");
        trek.render(cx);
        let selected = trek.window(cx, |window, cx| {
            gpui_kit::base::TextSelection::selected_text(window, cx)
        });
        assert!(
            trek.visible(cx, "quote-add"),
            "after Shift+Right: {selected:?}"
        );
        assert!(!selected.trim().is_empty() && !selected.contains("mock:say"));
        trek.press(cx, "shift-right");
        trek.render(cx);
        let longer = trek.window(cx, |window, cx| {
            gpui_kit::base::TextSelection::selected_text(window, cx)
        });
        assert!(
            longer.starts_with(&selected) && longer.len() > selected.len(),
            "{selected:?} to {longer:?}"
        );
        trek.press(cx, "shift-left");
        trek.render(cx);
        trek.click(cx, "quote-add");
        trek.type_text(cx, "Where?");
        trek.press(cx, "enter");
        trek.wait_done(cx, &id, RunState::Idle).await;
        let items = trek.items(cx, &id);
        let sent = items
            .iter()
            .rev()
            .find_map(|i| match i {
                Item::User { text, .. } => Some(text),
                _ => None,
            })
            .unwrap();
        let (quotes, words) = trek_core::quotes::split(sent);
        assert_eq!(words, "Where?");
        assert_eq!(quotes[0].text, selected);
        assert!(quotes[0].from.starts_with("user"), "{quotes:?}");
        assert!(
            !quotes[0].before.is_empty() && !quotes[0].after.is_empty(),
            "{quotes:?}"
        );
    });
}
