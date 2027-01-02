//! What a screen reader reads in Trek's window: the accessibility tree it builds once assistive
//! technology asks for one (`Window::activate_a11y` stands in for VoiceOver), read through
//! AccessKit's consumer, as the macOS, Windows and Linux adapters read it.
//!
//! The controls counted and the naming rule are the competitor benchmark's
//! (bench-report/scripts/axprobe.swift on branch bench/competitors-2026-11): a control has a name
//! when VoiceOver has a title, description, help or placeholder to say for it, or, for a text
//! field, its text.

mod common;

use accesskit_consumer::{Node, Tree, common_filter};
use common::{Trek, open, open_with, run};
use gpui_kit::accesskit::{
    Action, ActionData, ActionRequest, Live, NodeId, Role, TextPosition, TextSelection, Toggled,
    TreeId,
};
use gpui_kit::component::WindowExt as _;
use gpui_kit::component::button::Button;
use gpui_kit::{ParentElement as _, TestAppContext, VisualTestContext, px, size};
use serde_json::json;
use trek_app::settings_view::tint_at;
use trek_app::workspace::{Route, SettingsPage};
use trek_core::settings::Settings;
use trek_core::{HandHolding, RunState};

/// The roles the benchmark counts as controls, as AccessKit's macOS adapter maps them (a tab is
/// a radio button there, a switch a checkbox).
fn is_control(role: Role) -> bool {
    matches!(
        role,
        Role::Button
            | Role::DefaultButton
            | Role::CheckBox
            | Role::Switch
            | Role::TextInput
            | Role::MultilineTextInput
            | Role::PasswordInput
            | Role::SearchInput
            | Role::Link
            | Role::RadioButton
            | Role::Tab
            | Role::Slider
            | Role::ComboBox
            | Role::EditableComboBox
            | Role::DisclosureTriangle
            | Role::SpinButton
            | Role::Row
            | Role::Cell
    )
}

/// What VoiceOver says a control is called, by the benchmark's rule.
fn name(node: &Node) -> Option<String> {
    let said = node
        .label()
        .or_else(|| node.description())
        .or_else(|| node.placeholder().map(str::to_owned))
        .filter(|n| !n.trim().is_empty());
    if said.is_some() {
        return said;
    }
    let field = matches!(
        node.role(),
        Role::TextInput
            | Role::MultilineTextInput
            | Role::PasswordInput
            | Role::SearchInput
            | Role::Row
            | Role::Cell
    );
    field
        .then(|| node.value())
        .flatten()
        .filter(|v| !v.is_empty())
}

/// Every node VoiceOver is shown, in reading order.
fn shown<'a>(node: Node<'a>, out: &mut Vec<Node<'a>>) {
    for child in node.filtered_children(common_filter) {
        out.push(child);
        shown(child, out);
    }
}

/// The window's tree on the next frame, assistive technology attached.
fn tree(trek: &Trek, cx: &mut TestAppContext) -> Tree {
    trek.a11y_tree(cx)
}

struct Reading {
    controls: usize,
    named: usize,
    unnamed: Vec<String>,
    /// Enabled controls the keyboard can't give focus to.
    unreachable: Vec<String>,
    texts: Vec<String>,
}

fn read(tree: &Tree) -> Reading {
    let mut nodes = vec![];
    shown(tree.state().root(), &mut nodes);
    let mut reading = Reading {
        controls: 0,
        named: 0,
        unnamed: vec![],
        unreachable: vec![],
        texts: vec![],
    };
    for node in &nodes {
        if node.role() == Role::Label {
            reading.texts.extend(node.value());
        }
        if is_control(node.role()) {
            reading.controls += 1;
            if !node.is_disabled() && !node.is_focusable(&common_filter) {
                reading
                    .unreachable
                    .push(format!("{:?} {:?}", node.role(), name(node)));
            }
            match name(node) {
                Some(_) => reading.named += 1,
                None => reading.unnamed.push(format!(
                    "{:?} {:?} (author id {:?})",
                    node.role(),
                    node.bounding_box(),
                    node.author_id()
                )),
            }
        }
    }
    reading
}

fn find<'a>(tree: &'a Tree, f: impl Fn(&Node) -> bool) -> Option<Node<'a>> {
    let mut nodes = vec![];
    shown(tree.state().root(), &mut nodes);
    nodes.into_iter().find(|n| f(n))
}

fn appearance(cx: &mut TestAppContext, glass: bool) -> Trek {
    let trek = open_with(cx, |settings| {
        settings.appearance.glass = glass;
        settings.appearance.glass_tint = tint_at(50.);
        settings.appearance.reduce_motion = true;
    });
    // The Frost row is below the fold in an ordinary-height settings window.
    cx.simulate_window_resize(trek.window, size(px(1280.), px(2400.)));
    trek.update(cx, |ws, cx| {
        ws.navigate(Route::Settings(SettingsPage::Appearance), cx)
    });
    trek
}

fn node_id(node: &Node) -> NodeId {
    // The consumer's id holds the node's own id in its upper half.
    NodeId((u128::from(node.id()) >> 64) as u64)
}

fn a11y_action(trek: &Trek, cx: &mut TestAppContext, target: NodeId, action: Action) {
    trek.window(cx, |window, cx| {
        window.dispatch_a11y_action(
            ActionRequest {
                action,
                target_tree: TreeId::ROOT,
                target_node: target,
                data: None,
            },
            cx,
        )
    });
    cx.run_until_parked();
}

#[test]
fn appearance_slider_is_reached_by_tab_and_reports_keyboard_changes() {
    run(async |cx| {
        let trek = appearance(cx, true);
        let mut window = VisualTestContext::from_window(trek.window, cx);
        let initial = tree(&trek, cx);
        let slider = find(&initial, |n| n.role() == Role::Slider).expect("the Frost slider");
        assert_eq!(name(&slider).as_deref(), Some("Frost"));
        assert!(slider.is_focusable(&common_filter));
        let target = node_id(&slider);
        let reading = read(&initial);
        assert!(reading.unreachable.is_empty(), "{:?}", reading.unreachable);

        let unfocused_ring = window.debug_bounds("slider-ring").expect("the thumb ring");
        let focus = |cx: &mut TestAppContext| {
            trek.window(cx, |window, _| window.last_a11y_tree().unwrap().focus)
        };
        for _ in 0..=reading.controls {
            trek.press(cx, "tab");
            tree(&trek, cx);
            if focus(cx) == target {
                break;
            }
        }
        assert_eq!(focus(cx), target, "Tab reaches the slider's own node");
        let focused_ring = window.debug_bounds("slider-ring").expect("the focus ring");
        assert!(
            focused_ring.size.width > unfocused_ring.size.width
                && focused_ring.size.height > unfocused_ring.size.height,
            "the ring grows around the thumb on focus"
        );
        for (key, expected) in [
            ("right", 51.),
            ("up", 52.),
            ("left", 51.),
            ("down", 50.),
            ("pageup", 60.),
            ("pagedown", 50.),
            ("home", 0.),
            ("left", 0.),
            ("down", 0.),
            ("pagedown", 0.),
            ("end", 100.),
            ("right", 100.),
            ("up", 100.),
            ("pageup", 100.),
            ("ctrl-left", 100.),
        ] {
            trek.press(cx, key);
            let current = tree(&trek, cx);
            let slider = find(&current, |n| n.role() == Role::Slider).unwrap();
            assert_eq!(slider.numeric_value(), Some(expected as f64), "{key}");
            assert_eq!(focus(cx), target, "{key} keeps the slider focused");
            assert_eq!(
                trek.read(cx, |ws, _| ws.settings.appearance.glass_tint),
                tint_at(expected),
                "{key} updates the appearance"
            );
            assert_eq!(
                Settings::load().appearance.glass_tint,
                tint_at(expected),
                "{key} saves the appearance"
            );
        }

        for (action, expected) in [(Action::Decrement, 99.), (Action::Increment, 100.)] {
            a11y_action(&trek, cx, target, action);
            let current = tree(&trek, cx);
            let slider = find(&current, |n| n.role() == Role::Slider).unwrap();
            assert_eq!(slider.numeric_value(), Some(expected as f64));
            assert_eq!(Settings::load().appearance.glass_tint, tint_at(expected));
        }
        trek.press(cx, "tab");
        tree(&trek, cx);
        let next = focus(cx);
        assert_ne!(next, target, "Tab leaves the slider");
        trek.press(cx, "shift-tab");
        tree(&trek, cx);
        assert_eq!(focus(cx), target, "Shift-Tab returns to the slider");

        trek.update(cx, |ws, cx| {
            ws.settings.appearance.glass = false;
            cx.notify();
        });
        let disabled = tree(&trek, cx);
        let slider = find(&disabled, |n| node_id(n) == target).expect("the Frost slider");
        assert!(slider.is_disabled());
        assert_eq!(focus(cx), target, "the focused slider remains in tab order");
        assert!(
            window.debug_bounds("slider-ring").is_none(),
            "the disabled slider has no ring"
        );
        trek.press(cx, "tab");
        tree(&trek, cx);
        assert_eq!(focus(cx), next, "Tab moves to the same next control");
    });
}

/// Study's kinds wrap onto a second row in a narrow window: Tab still reaches the last of them,
/// and Return picks it.
#[test]
fn tab_reaches_the_study_kinds_on_the_second_row() {
    run(async |cx| {
        let trek = open(cx);
        trek.update(cx, |ws, cx| ws.navigate(Route::Study, cx));
        cx.simulate_window_resize(trek.window, size(px(760.), px(800.)));
        trek.render(cx);
        let (first, last) = (
            trek.bounds(cx, ("study-kind", 0usize)).unwrap(),
            trek.bounds(cx, ("study-kind", 7usize)).unwrap(),
        );
        assert!(last.top() >= first.bottom(), "Lesson is on a second row");
        // From the top of the window: in the composer Tab is the composer's.
        trek.window(cx, |window, cx| window.blur(cx));
        let current = tree(&trek, cx);
        let lesson = find(&current, |n| {
            n.role() == Role::RadioButton && name(n).as_deref() == Some("Lesson")
        })
        .expect("Lesson");
        let target = node_id(&lesson);
        let reached = (0..=read(&current).controls).any(|_| {
            trek.press(cx, "tab");
            tree(&trek, cx);
            trek.window(cx, |window, _| window.last_a11y_tree().unwrap().focus) == target
        });
        assert!(reached, "Tab reaches Lesson");
        trek.press(cx, "enter");
        assert_eq!(
            trek.read(cx, |ws, _| ws.study.kind),
            trek_core::study::Kind::Lesson
        );
    });
}

/// Who is on the job opens from the bar over the composer with the keyboard alone.
#[test]
fn tab_reaches_who_is_at_work_and_enter_opens_it() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.send(cx, "mock:subagents 60s");
        trek.wait(cx, "its agent's own sub-agents", move |ws| {
            ws.team_of(&id).is_some_and(|t| t.members.len() > 2)
        })
        .await;
        trek.render(cx);
        // From the top of the window: in the composer Tab is the composer's.
        trek.window(cx, |window, cx| window.blur(cx));
        let current = tree(&trek, cx);
        let bar = find(&current, |n| {
            n.role() == Role::Button && name(n).is_some_and(|n| n.ends_with("sub-agents"))
        })
        .expect("who is at work");
        let target = node_id(&bar);
        let reached = (0..=read(&current).controls).any(|_| {
            trek.press(cx, "tab");
            tree(&trek, cx);
            trek.window(cx, |window, _| window.last_a11y_tree().unwrap().focus) == target
        });
        assert!(reached, "Tab reaches it");
        trek.press(cx, "enter");
        trek.render(cx);
        assert!(trek.visible(cx, "sub-agents-list-card"));
    });
}

#[test]
fn disabled_appearance_slider_is_skipped_and_cannot_be_stepped() {
    run(async |cx| {
        let trek = appearance(cx, false);
        let initial = tree(&trek, cx);
        let slider = find(&initial, |n| n.role() == Role::Slider).expect("the Frost slider");
        assert!(slider.is_disabled());
        assert!(!slider.is_focusable(&common_filter));
        let before = slider.numeric_value();
        let target = node_id(&slider);
        for _ in 0..=read(&initial).controls {
            trek.press(cx, "tab");
            tree(&trek, cx);
            assert_ne!(
                trek.window(cx, |window, _| window.last_a11y_tree().unwrap().focus),
                target,
                "Tab skips the disabled slider"
            );
        }
        for action in [Action::Increment, Action::Decrement] {
            a11y_action(&trek, cx, target, action);
        }
        let current = tree(&trek, cx);
        assert_eq!(
            find(&current, |n| n.role() == Role::Slider)
                .unwrap()
                .numeric_value(),
            before
        );
        assert_eq!(
            trek.read(cx, |ws, _| ws.settings.appearance.glass_tint),
            tint_at(50.)
        );
    });
}

/// Nothing is built until assistive technology asks: the tree costs nothing without it.
#[test]
fn no_tree_is_built_until_assistive_technology_asks() {
    run(async |cx| {
        let trek = open(cx);
        trek.render(cx);
        assert!(
            trek.window(cx, |window, _| !window.is_a11y_active()
                && window.last_a11y_tree().is_none()),
            "no tree without assistive technology"
        );
    });
}

/// The window after a finished turn: nearly every control has a name, the sidebar's row says the
/// thread's title, the transcript's messages are groups of their text, and the composer is a
/// text field named for what it's for.
#[test]
fn a_screen_reader_can_name_the_controls_and_read_the_text() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.send(cx, "Describe the trailhead signs");
        trek.wait_done(cx, &id, RunState::Idle).await;
        let tree = tree(&trek, cx);
        let reading = read(&tree);

        assert!(
            reading.controls >= 15,
            "a working window's controls: {}",
            reading.controls
        );
        let share = reading.named as f64 / reading.controls as f64;
        assert!(
            share >= 0.95,
            "{} of {} controls named; unnamed: {:#?}",
            reading.named,
            reading.controls,
            reading.unnamed
        );

        assert!(
            reading.unreachable.is_empty(),
            "the keyboard reaches every control: {:#?}",
            reading.unreachable
        );

        let title = trek.read(cx, |ws, _| ws.thread(&id).unwrap().title.clone());
        let row = find(&tree, |n| {
            n.role() == Role::Button && n.label().is_some_and(|l| l.contains(&title))
        });
        assert!(row.is_some(), "the sidebar row reads the title {title:?}");

        let you = find(&tree, |n| {
            n.role() == Role::Group && n.label().as_deref() == Some("You")
        })
        .expect("the user's message is a group named for who sent it");
        let mut inside = vec![];
        shown(you, &mut inside);
        assert!(
            inside.iter().any(|n| n
                .value()
                .is_some_and(|v| v.contains("Describe the trailhead signs"))),
            "the message's text is read inside it"
        );

        assert!(
            find(&tree, |n| n.role() == Role::MultilineTextInput
                && n.label().as_deref() == Some("Message"))
            .is_some(),
            "the composer is a text field named Message"
        );
        assert!(
            reading.texts.len() >= 10,
            "visible text is readable: {:?}",
            reading.texts
        );
    });
}

/// An icon-only button is named by its tooltip, without the shortcut in it.
/// The welcome's small Trek is a picture: one image with one sentence, with none of the words
/// drawn in it read out and nothing in it to press.
#[test]
fn the_welcome_picture_is_read_as_one_sentence() {
    run(async |cx| {
        let trek = open(cx);
        trek.update(cx, |ws, cx| ws.open_onboarding(None, cx));
        trek.render(cx);
        assert!(trek.visible(cx, "ob-picture"));
        let tree = tree(&trek, cx);
        let picture = find(&tree, |n| {
            n.role() == Role::Image && name(n).is_some_and(|l| l.starts_with("A picture of Trek"))
        })
        .expect("the picture");
        let mut inside = vec![];
        shown(picture, &mut inside);
        assert_eq!(inside.len(), 0, "nothing in it is read");
        for drawn in ["Fix the checkout timeout", "Waiting for you", "Codex"] {
            assert!(
                find(&tree, |n| {
                    n.label().as_deref() == Some(drawn) || n.value().as_deref() == Some(drawn)
                })
                .is_none(),
                "{drawn}"
            );
        }
        assert!(find(&tree, |n| name(n).as_deref() == Some("Get started")).is_some());
    });
}

#[test]
fn icon_buttons_are_named_by_their_tooltips() {
    assert_eq!(trek_app::ui::spoken("Settings (⌘,)"), "Settings");
    assert_eq!(trek_app::ui::spoken("New thread (Ctrl+N)"), "New thread");
    assert_eq!(trek_app::ui::spoken("Open (2 files)"), "Open (2 files)");
    assert_eq!(trek_app::ui::spoken("Copy"), "Copy");
}

/// A turn is announced as it starts and as it ends, through a live region: not on a thread only
/// opened.
#[test]
fn a_finished_turn_is_announced() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.send(cx, "mock:long 2s");
        let working = tree(&trek, cx);
        assert!(
            trek.read(cx, |ws, _| ws.turn_running(&id)),
            "the turn is still under way"
        );
        assert!(
            announcer(&working).is_some_and(|v| v.ends_with("is working")),
            "working: {:?}",
            announcer(&working)
        );
        trek.wait_done(cx, &id, RunState::Idle).await;
        let done = tree(&trek, cx);
        assert!(
            announcer(&done).is_some_and(|v| v.ends_with("finished")),
            "finished: {:?}",
            announcer(&done)
        );
        settings_and_back(&trek, cx, Route::Thread(id));
        assert_eq!(announcer(&tree(&trek, cx)), None, "once is enough");
    });
}

/// What the live regions say, as each platform reads them: macOS announces a region's value,
/// Windows and Linux its name.
fn announced(tree: &Tree) -> Vec<String> {
    let mut nodes = vec![];
    shown(tree.state().root(), &mut nodes);
    (nodes.iter())
        .filter(|n| n.role() == Role::Status && n.live() == Live::Polite)
        .filter_map(|n| {
            assert_eq!(n.label(), n.value(), "named by what it says");
            n.value()
        })
        .collect()
}

/// What's announced of the turn, by the agent's name.
fn announcer(tree: &Tree) -> Option<String> {
    let agent = common::mock().display_name().to_string();
    (announced(tree).into_iter()).find(|said| said.starts_with(&agent))
}

/// Shift+Tab in the message box switches Plan mode with the keyboard staying where it is: which
/// way is announced, and nothing before the first switch.
#[test]
fn switching_plan_mode_is_announced() {
    run(async |cx| {
        let trek = open(cx);
        let plan =
            |tree: &Tree| (announced(tree).into_iter()).find(|said| said.starts_with("Plan mode"));
        assert_eq!(plan(&tree(&trek, cx)), None);
        trek.press(cx, "shift-tab");
        assert_eq!(plan(&tree(&trek, cx)).as_deref(), Some("Plan mode on"));
        trek.press(cx, "shift-tab");
        assert_eq!(plan(&tree(&trek, cx)).as_deref(), Some("Plan mode off"));

        // Going to a thread where it's the other way round is no switch.
        trek.press(cx, "shift-tab");
        let first = trek.quiet_thread(cx);
        let set = |cx: &mut TestAppContext, plan| {
            trek.update(cx, |ws, cx| {
                let scope = ws.focused_scope();
                let mut prefs = ws.prefs_in(&scope);
                prefs.plan = plan;
                ws.set_prefs_in(&scope, prefs, cx);
            })
        };
        set(cx, false);
        tree(&trek, cx);
        trek.quiet_thread(cx);
        assert_eq!(plan(&tree(&trek, cx)), None);
        // The command palette switches it without a key in the message box.
        set(cx, true);
        assert_eq!(plan(&tree(&trek, cx)).as_deref(), Some("Plan mode on"));
        trek.update(cx, |ws, cx| ws.navigate(Route::Thread(first), cx));
        assert_eq!(plan(&tree(&trek, cx)), None, "nobody switched it here");

        // Nor is coming back from another view, where the box is there anew.
        trek.press(cx, "shift-tab");
        assert!(plan(&tree(&trek, cx)).is_some());
        let here = trek.read(cx, |ws, _| ws.route.clone());
        settings_and_back(&trek, cx, here);
        assert_eq!(plan(&tree(&trek, cx)), None);
        trek.press(cx, "shift-tab");
        assert!(plan(&tree(&trek, cx)).is_some(), "a switch still is");
    });
}

fn settings_and_back(trek: &Trek, cx: &mut TestAppContext, here: Route) {
    trek.update(cx, |ws, cx| {
        ws.navigate(Route::Settings(SettingsPage::Appearance), cx)
    });
    tree(trek, cx);
    trek.update(cx, |ws, cx| ws.navigate(here, cx));
}

/// An approval is announced with what it asks, and its card is a group named for it, so a
/// screen reader on Deny or Allow says what would be allowed.
#[test]
fn an_approval_says_what_it_asks() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.send(cx, "permission mock:run cargo test");
        trek.wait_needs_you(cx, &id).await;
        let tree = tree(&trek, cx);
        let said = announcer(&tree).unwrap_or_default();
        assert!(
            said.contains("needs you") && said.contains("cargo test"),
            "announced: {said:?}"
        );
        let card = find(&tree, |n| {
            n.role() == Role::Group && n.label().is_some_and(|l| l.contains("wants to"))
        })
        .expect("the card is a named group");
        assert!(
            card.label().is_some_and(|l| l.contains("cargo test")),
            "it says the command: {:?}",
            card.label()
        );
        let mut inside = vec![];
        shown(card, &mut inside);
        for button in ["Deny", "Allow"] {
            assert!(
                inside.iter().any(|n| n.role() == Role::Button
                    && n.label().is_some_and(|l| l.starts_with(button))),
                "{button} is in it"
            );
        }
    });
}

/// A question's card and a plan's are groups named for who asks.
#[test]
fn a_question_and_a_plan_are_named_cards() {
    run(async |cx| {
        let trek = open(cx);
        for (prompt, name) in [("question", "has a question"), ("plan", "'s plan")] {
            let id = trek.send(cx, prompt);
            trek.wait_needs_you(cx, &id).await;
            let tree = tree(&trek, cx);
            assert!(
                find(&tree, |n| n.role() == Role::Group
                    && n.label().is_some_and(|l| l.ends_with(name)))
                .is_some(),
                "{prompt}: a group named …{name}"
            );
            assert!(
                announcer(&tree).is_some_and(|said| said.contains("needs you")),
                "{prompt} is announced"
            );
            if prompt == "question" {
                options_are_heard_with_their_question(&trek, cx);
            }
            trek.update(cx, |ws, cx| ws.navigate(Route::Draft { project: None }, cx));
        }
    });
}

/// The question card's options are choices under the question they answer, and say which is
/// picked.
fn options_are_heard_with_their_question(trek: &Trek, cx: &mut TestAppContext) {
    let rid = trek.request(cx, &trek.thread_id(cx));
    let picked = |tree: &Tree| -> Vec<(String, bool)> {
        let question = find(tree, |n| {
            n.role() == Role::Group && n.label().is_some_and(|l| l.contains("Which database"))
        })
        .expect("a group named by the question");
        let mut inside = vec![];
        shown(question, &mut inside);
        (inside.iter())
            .filter(|n| n.role() == Role::RadioButton)
            .map(|n| (name(n).unwrap(), n.toggled() == Some(Toggled::True)))
            .collect()
    };
    let before = picked(&tree(trek, cx));
    assert!(before.len() >= 2 && before.iter().all(|(_, on)| !on));
    trek.click(cx, format!("q-{rid}-0-1"));
    let after = picked(&tree(trek, cx));
    assert!(after[1].0.contains("Postgres") && after[1].1 && !after[0].1);
}

/// The message box has the focus as one types (not the window around it), and its text and caret
/// are there to walk: what an arrow key passes, the word it's in, the line it's on.
#[test]
fn the_message_box_has_the_focus_and_a_caret() {
    run(async |cx| {
        let trek = open(cx);
        let focused = |tree: &Tree| {
            let field = tree.state().focus().expect("something has the focus");
            (field.role(), field.label())
        };
        // (the character after the caret, the text up to it, whether a word starts there)
        let caret = |tree: &Tree| {
            let field = tree.state().focus().expect("the field");
            assert!(field.supports_text_ranges(), "its text can be walked");
            let at = field.text_selection().expect("a caret").end();
            let mut next = at.to_degenerate_range();
            if !at.is_document_end() {
                next.set_end(at.forward_to_character_end());
            }
            let mut before = at.to_degenerate_range();
            before.set_start(field.document_range().start());
            (next.text(), before.text(), at.is_word_start())
        };
        let message = (Role::MultilineTextInput, Some("Message".to_string()));

        let empty = tree(&trek, cx);
        assert_eq!(focused(&empty), message);
        assert_eq!(caret(&empty), (String::new(), String::new(), true));

        trek.type_text(cx, "two trail signs");
        let typed = tree(&trek, cx);
        assert_eq!(focused(&typed), message);
        assert_eq!(caret(&typed).1, "two trail signs");
        trek.press(cx, "left");
        assert_eq!(caret(&tree(&trek, cx)).0, "s", "the letter passed");
        for _ in 0.."sign".len() {
            trek.press(cx, "left");
        }
        assert_eq!(
            caret(&tree(&trek, cx)),
            ("s".into(), "two trail ".into(), true),
            "a word starts here"
        );
        trek.press(cx, "backspace");
        assert_eq!(caret(&tree(&trek, cx)).1, "two trail");

        trek.press(cx, "shift-home");
        let selected = tree(&trek, cx);
        let field = selected.state().focus().unwrap();
        assert_eq!(field.text_selection().unwrap().text(), "two trail");
    });
}

/// A message too long for one row is read a row at a time, as Up and Down go through it, and End
/// stays on the row it was pressed on.
#[test]
fn a_wrapped_message_is_read_by_rows() {
    run(async |cx| {
        let trek = open(cx);
        let long = "seven steady hikers follow the marked ridge trail ".repeat(12);
        let long = long.trim_end();
        trek.type_text(cx, long);
        // The row the caret is on.
        let row = |tree: &Tree| {
            let field = tree.state().focus().expect("the field");
            let at = field.text_selection().expect("a caret").end();
            let mut row = at.to_degenerate_range();
            if !at.is_line_start() {
                row.set_start(at.backward_to_line_start());
            }
            if !at.is_line_end() {
                row.set_end(at.forward_to_line_end());
            }
            row.text()
        };
        let last = row(&tree(&trek, cx));
        assert!(
            !last.is_empty() && last.len() < long.len() / 2 && long.ends_with(&last),
            "the last row: {last:?}"
        );
        trek.press(cx, "up");
        let above = row(&tree(&trek, cx));
        assert!(
            long.ends_with(&format!("{above}{last}")),
            "the row above: {above:?}"
        );
        trek.press(cx, "end");
        assert_eq!(row(&tree(&trek, cx)), above, "End stays on its row");
        trek.press(cx, "home");
        assert_eq!(row(&tree(&trek, cx)), above, "and so does Home");
    });
}

/// A screen reader can put the caret in the message box, and select in it.
#[test]
fn a_screen_reader_puts_the_caret() {
    run(async |cx| {
        let trek = open(cx);
        trek.type_text(cx, "two trails");
        for (anchor, focus) in [(4, 4), (0, 3), (10, 4)] {
            let (field, run) = {
                let tree = tree(&trek, cx);
                let field = tree.state().focus().expect("the field");
                let run = field.text_selection_focus().expect("a caret");
                (node_id(&field), node_id(run.inner_node()))
            };
            let at = |character_index| TextPosition {
                node: run,
                character_index,
            };
            let selection = TextSelection {
                anchor: at(anchor),
                focus: at(focus),
            };
            trek.window(cx, |window, cx| {
                window.dispatch_a11y_action(
                    ActionRequest {
                        action: Action::SetTextSelection,
                        target_tree: TreeId::ROOT,
                        target_node: field,
                        data: Some(ActionData::SetTextSelection(selection)),
                    },
                    cx,
                )
            });
            cx.run_until_parked();
            let tree = tree(&trek, cx);
            let field = tree.state().focus().expect("the field");
            assert_eq!(
                field.raw_text_selection(),
                Some(&selection),
                "{anchor} to {focus}"
            );
        }
    });
}

/// What a screen reader is at: its role and its name.
fn focused(trek: &Trek, cx: &mut TestAppContext) -> (Role, String) {
    let tree = tree(trek, cx);
    let at = tree.state().focus().expect("something has the focus");
    (at.role(), at.label().unwrap_or_default())
}

/// A menu keeps the keyboard and marks one of its rows: that's the one a screen reader is at.
#[test]
fn the_row_a_menu_marks_is_the_one_read() {
    run(async |cx| {
        let trek = open(cx);
        trek.render(cx);
        trek.click(cx, "attach");
        trek.press(cx, "down");
        let (role, first) = focused(&trek, cx);
        assert_eq!(role, Role::MenuItem);
        assert!(!first.is_empty());
        trek.press(cx, "down");
        let (role, second) = focused(&trek, cx);
        assert_eq!(role, Role::MenuItem);
        assert!(!second.is_empty() && second != first, "{second}");
    });
}

/// A list beside a field that keeps the keyboard: typing is heard from the field, and once an
/// arrow key moves in the list, its rows are.
#[test]
fn the_rows_of_a_list_beside_a_field_are_read_once_an_arrow_is_pressed() {
    run(async |cx| {
        let trek = open(cx);
        for (keys, open) in [("the palette", true), ("commands", false)] {
            match open {
                true => trek.press(cx, "secondary-k"),
                false => trek.type_text(cx, "/"),
            }
            let (role, _) = focused(&trek, cx);
            assert!(is_control(role), "{keys}: the field at first, not {role:?}");
            trek.press(cx, "down");
            let (role, row) = focused(&trek, cx);
            assert_eq!(role, Role::ListBoxOption, "{keys}");
            assert!(!row.is_empty(), "{keys}");
            let read = tree(&trek, cx);
            let at = read.state().focus().unwrap();
            // From 0, as AccessKit has it: the second.
            assert_eq!(at.position_in_set(), Some(1), "{keys}");
            assert!(at.size_of_set() > Some(1), "{keys}");
            trek.press(cx, "down");
            assert_ne!(focused(&trek, cx).1, row, "{keys}");
            trek.type_text(cx, "a");
            let (role, _) = focused(&trek, cx);
            assert!(is_control(role), "{keys}: the field again, not {role:?}");
            trek.press(cx, "escape");
        }
    });
}

/// Another field that takes the keyboard is what's read then, not the row of a list left open
/// beside the first.
#[test]
fn a_list_left_open_beside_a_field_isnt_read_from_another_one() {
    run(async |cx| {
        let trek = open(cx);
        trek.render(cx);
        for models in [false, true] {
            if models {
                trek.click(cx, "model-pill");
                trek.render(cx);
                trek.click(cx, "mm-model");
            } else {
                trek.type_text(cx, "/");
            }
            trek.press(cx, "down");
            assert_eq!(focused(&trek, cx).0, Role::ListBoxOption);
            trek.press(cx, "secondary-k");
            let (role, name) = focused(&trek, cx);
            assert!(is_control(role), "the palette's field, not {role:?} {name}");
            trek.press(cx, "escape");
            trek.press(cx, "escape");
        }
    });
}

/// The models are a list beside its search field.
#[test]
fn the_models_are_read_as_the_arrows_go_through_them() {
    run(async |cx| {
        let trek = open(cx);
        trek.render(cx);
        trek.click(cx, "model-pill");
        trek.render(cx);
        trek.click(cx, "mm-model");
        trek.press(cx, "down");
        let (role, first) = focused(&trek, cx);
        assert_eq!(role, Role::ListBoxOption);
        assert!(!first.is_empty());
        trek.press(cx, "down");
        assert_ne!(focused(&trek, cx).1, first);
    });
}

/// A key's field is a password's to a screen reader, which then doesn't say what is typed there,
/// and nothing in the window gives it the key.
#[test]
fn a_key_s_field_keeps_it_to_itself() {
    run(async |cx| {
        let trek = open(cx);
        trek.update(cx, |ws, cx| {
            ws.navigate(Route::Settings(SettingsPage::Models), cx)
        });
        let field = {
            let tree = tree(&trek, cx);
            let field = find(&tree, |n| n.role() == Role::PasswordInput).expect("a key's field");
            let rows = ["Anthropic", "OpenAI"].map(|provider| {
                find(&tree, |n| {
                    n.role() == Role::Group && n.label().as_deref() == Some(provider)
                })
                .unwrap_or_else(|| panic!("{provider}'s row is named for it"))
            });
            assert!(
                rows.iter().all(|row| {
                    let mut inside = vec![];
                    shown(*row, &mut inside);
                    inside.iter().any(|n| n.role() == Role::PasswordInput)
                }),
                "whose key a field takes is heard with it"
            );
            node_id(&field)
        };
        a11y_action(&trek, cx, field, Action::Focus);
        trek.type_text(cx, "made-up");
        let typed = tree(&trek, cx);
        let focused = typed.state().focus().expect("the field");
        assert_eq!(
            (node_id(&focused), focused.role()),
            (field, Role::PasswordInput)
        );
        let mut nodes = vec![];
        shown(typed.state().root(), &mut nodes);
        for node in nodes {
            let said = [node.label(), node.value(), node.description()];
            assert!(
                !said.iter().flatten().any(|s| s.contains("made-up")),
                "{:?} says the key",
                node.role()
            );
        }
    });
}

/// A sub-agent's request, whose card is up in its parent's thread, is announced there.
#[test]
fn a_sub_agent_s_request_is_announced_to_its_parent() {
    run(async |cx| {
        let trek = open(cx);
        let parent = trek.quiet_thread(cx);
        trek.update(cx, |ws, cx| {
            ws.set_hand_holding(Some(&parent), HandHolding::Supervised, cx)
        })
        .unwrap();
        let asks = json!({ "title": "Migrate", "prompt": "mock:permission", "mode": "implement" });
        let doer = trek
            .update(cx, |ws, cx| ws.delegate(&parent, &asks, cx))
            .unwrap();
        trek.wait_needs_you(cx, &doer).await;
        trek.update(cx, |ws, cx| ws.navigate(Route::Thread(parent.clone()), cx));
        let said = announcer(&tree(&trek, cx)).unwrap_or_default();
        assert!(said.contains("needs you"), "announced: {said:?}");
    });
}

/// A dialog that opens has the focus and says its title, and its buttons are in it.
#[test]
fn a_dialog_says_what_it_asks() {
    run(async |cx| {
        let trek = open(cx);
        trek.window(cx, |window, cx| {
            window.open_dialog(cx, |dialog, _, _| {
                dialog
                    .title("Remove project?")
                    .child("Its files stay where they are.")
                    .footer(Button::new("remove").label("Remove"))
            })
        });
        let tree = tree(&trek, cx);
        let dialog = tree.state().focus().expect("something has the focus");
        assert_eq!(
            (dialog.role(), dialog.label().as_deref()),
            (Role::Dialog, Some("Remove project?"))
        );
        let mut inside = vec![];
        shown(dialog, &mut inside);
        assert!(
            inside
                .iter()
                .any(|n| n.role() == Role::Button && n.label().as_deref() == Some("Remove")),
            "its button is in it"
        );
    });
}

/// The window's own node is as large as the window: Orca looks for what's on screen inside it.
#[test]
fn the_window_says_how_large_it_is() {
    run(async |cx| {
        let trek = open(cx);
        cx.simulate_window_resize(trek.window, size(px(1200.), px(800.)));
        let tree = tree(&trek, cx);
        let scale = trek.window(cx, |window, _| window.scale_factor()) as f64;
        let bounds = tree.state().root().bounding_box().expect("its bounds");
        assert_eq!(
            (bounds.width(), bounds.height()),
            (1200. * scale, 800. * scale)
        );
    });
}

/// What a click does, a screen reader's press does: a sidebar row opens its thread.
#[test]
fn pressing_a_row_through_assistive_technology_opens_it() {
    run(async |cx| {
        let trek = open(cx);
        let first = trek.send(cx, "First trail");
        trek.wait_done(cx, &first, RunState::Idle).await;
        let project = trek.project.clone();
        trek.update(cx, |ws, cx| {
            ws.navigate(
                trek_app::workspace::Route::Draft {
                    project: Some(project),
                },
                cx,
            )
        });
        let tree = tree(&trek, cx);
        let title = trek.read(cx, |ws, _| ws.thread(&first).unwrap().title.clone());
        let row = find(&tree, |n| {
            n.role() == Role::Button && n.label().is_some_and(|l| l.contains(&title))
        })
        .expect("the row");
        assert!(row.is_clickable(&common_filter), "a row can be pressed");
        let target = node_id(&row);
        a11y_action(&trek, cx, target, Action::Click);
        assert_eq!(
            trek.read(cx, |ws, _| ws.route.clone()),
            trek_app::workspace::Route::Thread(first),
            "the row opened its thread"
        );
    });
}
