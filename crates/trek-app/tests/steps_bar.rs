//! The line above the prompt that says which step the agent is on, and its list: what it says as
//! the agent's list comes late, changes, shrinks or stops short, and that nothing shows without one.

mod common;

use common::*;
use gpui_kit::{Role, TestAppContext, px, size};
use trek_agents::AgentEvent;
use trek_app::workspace::{Clock, Route, Scope};
use trek_core::steps::State::{self, Active, Done, Pending};
use trek_core::steps::{Change, Said};
use trek_core::store::{Item, Store, now_ms};
use trek_core::{AgentId, Effort, HandHolding, RunState};

/// A turn that runs until it's stopped.
async fn at_work(trek: &Trek, cx: &mut TestAppContext) -> String {
    let id = trek.send(cx, "mock:wait 10m");
    let tid = id.clone();
    trek.wait(cx, "the turn to start", move |ws| ws.turn_running(&tid))
        .await;
    id
}

fn list(steps: &[(&str, State)]) -> Change {
    Change::All(
        (steps.iter())
            .map(|(text, state)| Said {
                id: None,
                text: text.to_string(),
                state: *state,
            })
            .collect(),
    )
}

/// The agent says `change` of its list, `at` seconds in.
fn says(trek: &Trek, cx: &mut TestAppContext, id: &str, at: i64, change: Change) {
    trek.update(cx, |ws, cx| {
        ws.clock = Clock::new(move || 1_000_000 + at * 1000);
        ws.apply_events(id, vec![AgentEvent::Steps(change)], cx)
    });
    trek.render(cx);
}

/// What a screen reader is told of the line, and of each row under it while it's open.
fn read(trek: &Trek, cx: &mut TestAppContext) -> (Option<String>, Vec<String>) {
    let tree = trek.a11y_tree(cx);
    let (mut line, mut rows) = (None, vec![]);
    let mut left = vec![tree.state().root()];
    while let Some(node) = left.pop() {
        let name = node.label().unwrap_or_default();
        match node.role() {
            Role::ListItem => rows.push(name),
            Role::Button if name.contains("Step ") || name.contains("steps done") => {
                line = Some(name)
            }
            _ => {}
        }
        let mut under: Vec<_> = node.children().collect();
        under.reverse();
        left.extend(under);
    }
    (line, rows)
}

fn line(trek: &Trek, cx: &mut TestAppContext) -> String {
    read(trek, cx).0.unwrap_or_default()
}

/// Tab until the keyboard is on what's called `name`.
fn tab_to(trek: &Trek, cx: &mut TestAppContext, name: &str) {
    for _ in 0..80 {
        trek.press(cx, "tab");
        trek.a11y_tree(cx);
        let on = trek.window(cx, |window, _| {
            let tree = window.last_a11y_tree().unwrap();
            let focus = tree.focus;
            (tree.nodes.iter().find(|(id, _)| *id == focus))
                .and_then(|(_, n)| n.label().map(str::to_string))
        });
        if on.is_some_and(|l| l.starts_with(name)) {
            return;
        }
    }
    panic!("the keyboard never came to {name}");
}

const SIX: [&str; 6] = ["Read", "Plan", "Write", "Test", "Document", "Ship"];

/// The six, with `on` (from 0) the one the agent is on.
fn six(on: usize) -> Change {
    let state = |ix: usize| match ix.cmp(&on) {
        std::cmp::Ordering::Less => Done,
        std::cmp::Ordering::Equal => Active,
        std::cmp::Ordering::Greater => Pending,
    };
    list(
        &(SIX.iter().enumerate())
            .map(|(ix, s)| (*s, state(ix)))
            .collect::<Vec<_>>(),
    )
}

#[test]
fn no_list_no_line_and_a_late_one_shows_where_it_stands() {
    run(async |cx| {
        let trek = open(cx);
        assert!(!trek.visible(cx, "steps-bar"));
        let id = at_work(&trek, cx).await;
        trek.render(cx);
        assert!(!trek.visible(cx, "steps-bar"), "a turn with no list");
        says(&trek, cx, &id, 60, six(2));
        assert_eq!(line(&trek, cx), "Step 3 of 6: Write");
        assert!(trek.visible(cx, "steps-bar-words"));
        assert!(
            !trek.visible(cx, "steps-bar-list"),
            "closed until asked for"
        );

        trek.click(cx, "steps-bar-head");
        trek.render(cx);
        assert!(!trek.visible(cx, "steps-bar-words"), "the list has them");
        // What was done before Trek saw the list has no time.
        assert_eq!(
            read(&trek, cx).1,
            [
                "Done: Read",
                "Done: Plan",
                "Now: Write",
                "To do: Test",
                "To do: Document",
                "To do: Ship"
            ]
        );
        // On two at once.
        says(
            &trek,
            cx,
            &id,
            65,
            list(&[("Read", Done), ("Plan", Active), ("Write", Active)]),
        );
        let (head, rows) = read(&trek, cx);
        assert_eq!(head.as_deref(), Some("Step 2 of 3: Plan"));
        assert_eq!(rows, ["Done: Read", "Now: Plan", "Now: Write"]);
        trek.click(cx, "steps-bar-head");
        trek.render(cx);
        assert!(!trek.visible(cx, "steps-bar-list"));
        // The agent lets its list go.
        says(&trek, cx, &id, 70, list(&[]));
        assert!(!trek.visible(cx, "steps-bar"));
    });
}

#[test]
fn a_list_that_changes_says_what_was_added_and_how_long_steps_took() {
    run(async |cx| {
        let trek = open(cx);
        let id = at_work(&trek, cx).await;
        says(&trek, cx, &id, 0, six(0));
        says(&trek, cx, &id, 7, six(1));
        trek.click(cx, "steps-bar-head");
        says(
            &trek,
            cx,
            &id,
            18,
            list(&[
                ("Read", Done),
                ("Plan", Done),
                ("Ask", Active),
                ("Write", Pending),
                ("Test", Pending),
                ("Document", Pending),
                ("Ship", Pending),
            ]),
        );
        let (head, rows) = read(&trek, cx);
        assert_eq!(head.as_deref(), Some("Step 3 of 7: Ask"));
        assert_eq!(
            rows[..4],
            [
                "Done: Read, 7s",
                "Done: Plan, 11s",
                "Now: Ask, added",
                "To do: Write"
            ]
        );
        // It shrinks.
        let fewer = [
            ("Read", Done),
            ("Plan", Done),
            ("Ask", Done),
            ("Ship", Active),
        ];
        says(&trek, cx, &id, 20, list(&fewer));
        let (head, rows) = read(&trek, cx);
        assert_eq!(head.as_deref(), Some("Step 4 of 4: Ship"));
        assert_eq!(rows[2..], ["Done: Ask, added, 2s", "Now: Ship"]);
        // And it's done: nothing is "added" to a list that's over.
        let all = [
            ("Read", Done),
            ("Plan", Done),
            ("Ask", Done),
            ("Ship", Done),
        ];
        says(&trek, cx, &id, 95, list(&all));
        let (head, rows) = read(&trek, cx);
        assert_eq!(head.as_deref(), Some("All 4 steps done"));
        assert_eq!(rows[2..], ["Done: Ask, 2s", "Done: Ship, 1m 15s"]);
        // Another list takes its place.
        says(
            &trek,
            cx,
            &id,
            99,
            list(&[("Tidy up", Active), ("Report", Pending)]),
        );
        assert_eq!(read(&trek, cx).1, ["Now: Tidy up", "To do: Report"]);
    });
}

/// Stopped or failed, no step looks as if it still ran.
#[test]
fn a_turn_that_stops_short_leaves_its_list_with_nothing_running() {
    run(async |cx| {
        let trek = open(cx);
        let id = at_work(&trek, cx).await;
        says(&trek, cx, &id, 0, six(2));
        trek.click(cx, "steps-bar-head");
        trek.update(cx, |ws, cx| ws.interrupt(&id, cx));
        trek.wait_done(cx, &id, RunState::Idle).await;
        let (head, rows) = read(&trek, cx);
        assert_eq!(head.as_deref(), Some("2 of 6 steps done"));
        assert_eq!(rows[1..4], ["Done: Plan", "To do: Write", "To do: Test"]);

        // Told to go on, the agent's list still holds; what it took is unknown now.
        trek.send(cx, "mock:wait 10m");
        let tid = id.clone();
        trek.wait(cx, "the turn to start", move |ws| ws.turn_running(&tid))
            .await;
        trek.render(cx);
        assert!(!trek.visible(cx, "steps-bar"), "asked for something else");
        says(&trek, cx, &id, 100, six(2));
        says(&trek, cx, &id, 200, six(3));
        let rows = read(&trek, cx).1;
        assert_eq!(rows[2..4], ["Done: Write", "Now: Test"]);

        let fails = AgentEvent::TurnComplete {
            error: Some("It broke".into()),
        };
        trek.update(cx, |ws, cx| ws.apply_events(&id, vec![fails], cx));
        let (head, rows) = read(&trek, cx);
        assert_eq!(head.as_deref(), Some("3 of 6 steps done"));
        assert!(!rows.iter().any(|r| r.starts_with("Now")), "{rows:?}");
    });
}

#[test]
fn each_thread_has_its_own_list_open_or_closed() {
    run(async |cx| {
        let trek = open(cx);
        let id = at_work(&trek, cx).await;
        says(&trek, cx, &id, 0, six(1));
        trek.click(cx, "steps-bar-head");
        trek.render(cx);
        let other = trek.quiet_thread(cx);
        trek.update(cx, |ws, cx| ws.navigate(Route::Thread(other.clone()), cx));
        trek.render(cx);
        assert!(!trek.visible(cx, "steps-bar"));
        // It goes on out of sight.
        says(&trek, cx, &id, 9, six(2));
        assert!(!trek.visible(cx, "steps-bar"));
        trek.update(cx, |ws, cx| ws.navigate(Route::Thread(id.clone()), cx));
        trek.render(cx);
        let (head, rows) = read(&trek, cx);
        assert_eq!(head.as_deref(), Some("Step 3 of 6: Write"));
        assert_eq!(rows[1], "Done: Plan, 9s");
    });
}

#[test]
fn a_restart_keeps_the_list_and_what_the_rewind_took_back_takes_it() {
    run(async |cx| {
        let dir = new_project("steps-restart");
        let db = dir.join("trek.sqlite");
        let project = new_project("project");
        let id = {
            let store = Store::open(&db).expect("store");
            let mut t = store
                .create_thread(
                    Some(&project),
                    mock(),
                    None,
                    Effort::Medium,
                    HandHolding::Auto,
                )
                .expect("thread");
            t.title = "Write the parser".into();
            store.save_thread(&t).unwrap();
            let user = Item::User {
                text: "Write it".into(),
                images: vec![],
                at: Some(now_ms()),
                resume: None,
                aside: false,
            };
            let said = Item::Assistant {
                text: "On it.".into(),
            };
            store_items(&store, &t.id, vec![user, said]);
            let mut steps = trek_core::steps::Steps::default();
            steps.apply(&mock().key(), six(2), now_ms() - 60_000);
            store.set_steps(&t.id, &steps).unwrap();
            t.id
        };
        let store = Store::open(&db).expect("store");
        let mut settings = settings();
        settings.user_projects.push(project.display().to_string());
        let (ws, root, window) = launch(cx, store, settings);
        let trek = Trek {
            ws,
            root,
            window,
            project,
        };
        trek.update(cx, |ws, cx| ws.navigate(Route::Thread(id.clone()), cx));
        trek.wait_until(cx, "the thread to be read", |trek, cx| {
            trek.render(cx);
            trek.visible(cx, "steps-bar")
        })
        .await;
        assert_eq!(line(&trek, cx), "2 of 6 steps done");

        let item = trek.read(cx, |ws, _| ws.live[&id].items.ids()[0].clone());
        trek.update(cx, |ws, cx| ws.rewind(&id, &item, false, cx));
        trek.render(cx);
        assert!(!trek.visible(cx, "steps-bar"));
        let kept = trek.read(cx, |ws, _| ws.store.steps(&id).unwrap());
        assert!(kept.is_none_or(|s| s.steps.is_empty()));
    });
}

/// The list is the agent's that made it.
#[test]
fn another_agent_in_the_thread_doesnt_take_the_list_over() {
    run(async |cx| {
        let trek = open(cx);
        let id = at_work(&trek, cx).await;
        says(&trek, cx, &id, 0, six(2));
        trek.update(cx, |ws, cx| ws.interrupt(&id, cx));
        trek.wait_done(cx, &id, RunState::Idle).await;
        trek.render(cx);
        assert!(trek.visible(cx, "steps-bar"));
        let relay = AgentId::Direct(trek_core::catalog::MOCK_RELAY_PROVIDER.into());
        trek.update(cx, |ws, cx| {
            let prefs = trek_app::workspace::Prefs {
                agent: relay,
                ..ws.chosen_prefs_in(&Scope::Main)
            };
            ws.choose_prefs_in(&Scope::Main, prefs, cx);
        });
        trek.send(cx, "mock:wait 10m");
        let tid = id.clone();
        trek.wait(cx, "the turn to start", move |ws| ws.turn_running(&tid))
            .await;
        trek.render(cx);
        assert!(!trek.visible(cx, "steps-bar"));
    });
}

#[test]
fn a_long_list_scrolls_to_the_step_it_is_on_and_by_keyboard() {
    run(async |cx| {
        let trek = open(cx);
        let id = at_work(&trek, cx).await;
        let names: Vec<String> = (0..260)
            .map(|i| {
                format!(
                    "Step number {i} {}",
                    "with a good many words ".repeat(i % 7)
                )
            })
            .collect();
        let at = |on: usize| {
            list(
                &(names.iter().enumerate())
                    .map(|(ix, n)| {
                        let state = match ix.cmp(&on) {
                            std::cmp::Ordering::Less => Done,
                            std::cmp::Ordering::Equal => Active,
                            std::cmp::Ordering::Greater => Pending,
                        };
                        (n.as_str(), state)
                    })
                    .collect::<Vec<_>>(),
            )
        };
        says(&trek, cx, &id, 0, at(90));
        // The keyboard reaches the line and opens it.
        tab_to(&trek, cx, "Step 91 of 260");
        trek.press(cx, "enter");
        trek.render(cx);
        trek.render(cx);
        let list = trek.bounds(cx, "steps-bar-list").expect("the list");
        assert!(list.size.height <= px(280.), "{list:?}");
        let rows: Vec<usize> = (0..200)
            .filter(|ix| trek.visible(cx, ("steps-bar-row", *ix)))
            .collect();
        assert!(rows.contains(&90), "{rows:?} are on screen in {list:?}");
        let row = trek.bounds(cx, ("steps-bar-row", 90usize)).unwrap();
        assert!(list.contains(&row.center()), "{row:?} in {list:?}");
        // The prompt is still there to write in.
        let card = trek.bounds(cx, "composer-card").unwrap();
        assert!(card.bottom() <= px(820.));

        let before = row.top();
        trek.press(cx, "down");
        trek.render(cx);
        let moved = trek.bounds(cx, ("steps-bar-row", 90usize)).unwrap();
        assert!(moved.top() < before, "{moved:?} was at {before:?}");
        trek.press(cx, "home");
        trek.render(cx);
        let first = trek.bounds(cx, ("steps-bar-row", 0usize)).unwrap();
        assert!(list.contains(&first.center()));
        // Scrolled away, it stays there until the agent comes to the next step.
        says(&trek, cx, &id, 3, at(90));
        assert!(list.contains(&trek.bounds(cx, ("steps-bar-row", 0usize)).unwrap().center()));
        says(&trek, cx, &id, 4, at(91));
        trek.render(cx);
        let row = trek.bounds(cx, ("steps-bar-row", 91usize)).unwrap();
        assert!(list.contains(&row.center()), "{row:?} in {list:?}");
        trek.press(cx, "end");
        trek.render(cx);
        let more = trek
            .bounds(cx, "steps-bar-more")
            .expect("what isn't drawn is counted");
        assert!(list.contains(&more.center()));

        // A narrow window: the line stays one line, within the prompt's sides.
        trek.press(cx, "enter");
        cx.simulate_window_resize(trek.window, size(px(520.), px(600.)));
        trek.render(cx);
        let head = trek.bounds(cx, "steps-bar-head").unwrap();
        let card = trek.bounds(cx, "composer-card").unwrap();
        assert!(head.size.height <= px(34.), "{head:?}");
        assert!(head.left() >= card.left() && head.right() <= card.right());
        let title = trek.bounds(cx, "steps-bar-title").unwrap();
        assert!(title.right() < head.right());
    });
}

#[test]
fn an_open_list_leaves_the_prompt_whole_where_there_is_little_room() {
    run(async |cx| {
        let trek = open(cx);
        let id = at_work(&trek, cx).await;
        let names: Vec<String> = (0..40).map(|i| format!("Page {i}")).collect();
        let steps = (names.iter().enumerate())
            .map(|(ix, n)| (n.as_str(), if ix == 20 { Active } else { Pending }))
            .collect::<Vec<_>>();
        says(&trek, cx, &id, 0, list(&steps));
        trek.click(cx, "steps-bar-head");
        // What's measured in one frame shows in the next.
        let settle = |cx: &mut TestAppContext| (0..8).for_each(|_| trek.render(cx));
        for (height, tallest) in [(800., 275.), (400., 130.), (440., 150.), (800., 275.)] {
            cx.simulate_window_resize(trek.window, size(px(1000.), px(height)));
            settle(cx);
            let list = trek.bounds(cx, "steps-bar-list").expect("the list");
            let under = trek
                .bounds(cx, "composer-status")
                .expect("what's under the prompt");
            assert!(under.bottom() <= px(height), "{under:?} in {height}");
            assert!(list.size.height <= px(tallest), "{list:?} in {height}");
            assert!(
                list.size.height >= px(tallest * 0.35),
                "{list:?} in {height}"
            );
            let row = trek
                .bounds(cx, ("steps-bar-row", 20usize))
                .expect("its step");
            assert!(list.contains(&row.center()), "{row:?} in {list:?}");
        }
        let tall = |cx: &mut TestAppContext| {
            let list = trek.bounds(cx, "steps-bar-list").unwrap();
            list.size.height
        };
        assert!(tall(cx) > px(200.), "it has its room again");

        // Large text takes the room, and gives it back.
        cx.simulate_window_resize(trek.window, size(px(1000.), px(440.)));
        let text_size = |cx: &mut TestAppContext, size: f32| {
            cx.update(|cx| trek_app::system::apply_ui_font_size(size, cx));
            settle(cx);
        };
        text_size(cx, trek_core::settings::DEFAULT_UI_FONT_SIZE);
        let before = tall(cx);
        text_size(cx, 20.);
        let under = trek.bounds(cx, "composer-status").unwrap();
        assert!(under.bottom() <= px(440.), "{under:?}");
        assert!(tall(cx) < before, "{:?}, before {before:?}", tall(cx));
        text_size(cx, trek_core::settings::DEFAULT_UI_FONT_SIZE);
        assert_eq!(tall(cx), before);
    });
}

#[test]
fn a_long_prompt_in_a_low_pane_stays_whole_over_an_open_list() {
    run(async |cx| {
        let trek = open(cx);
        let id = at_work(&trek, cx).await;
        let names: Vec<String> = (0..40).map(|i| format!("Page {i}")).collect();
        let steps = (names.iter().enumerate())
            .map(|(ix, n)| (n.as_str(), if ix == 20 { Active } else { Pending }))
            .collect::<Vec<_>>();
        says(&trek, cx, &id, 0, list(&steps));
        cx.simulate_window_resize(trek.window, size(px(1000.), px(460.)));
        let composer = trek.window(cx, |_, cx| trek.root.read(cx).composer.clone());
        let write = |cx: &mut TestAppContext, lines: usize| {
            trek.window(cx, |window, cx| {
                let text = vec!["A line"; lines].join("\n");
                composer.update(cx, |c, cx| c.set_text(&text, window, cx));
            });
            (0..8).for_each(|_| trek.render(cx));
        };
        let whole = |cx: &mut TestAppContext| {
            let under = trek.bounds(cx, "composer-status");
            under.is_some_and(|b| b.bottom() <= px(460.))
        };
        let tall = |cx: &mut TestAppContext| {
            let list = trek.bounds(cx, "steps-bar-list");
            list.map_or(px(0.), |l| l.size.height)
        };
        // As many lines as the pane has room for by themselves.
        let fit: Vec<usize> = (1..=12)
            .take_while(|lines| {
                write(cx, *lines);
                whole(cx)
            })
            .collect();
        write(cx, 1);
        trek.click(cx, "steps-bar-head");
        let heights: Vec<_> = (fit.iter())
            .map(|lines| {
                write(cx, *lines);
                assert!(whole(cx), "{lines} lines over the open list, of {fit:?}");
                tall(cx)
            })
            .collect();
        assert!(heights[0] > px(100.), "{heights:?}");
        assert!(heights.is_sorted_by(|a, b| a >= b), "{heights:?}");
        // No room for a row: the line has the step's words again.
        assert_eq!(heights.last(), Some(&px(0.)), "{heights:?}");
        assert!(trek.visible(cx, "steps-bar-words"));
        // And its height back with the prompt's.
        write(cx, 1);
        assert_eq!(tall(cx), heights[0]);
        assert!(!trek.visible(cx, "steps-bar-words"));
        let list = trek.bounds(cx, "steps-bar-list").unwrap();
        let row = (trek.bounds(cx, ("steps-bar-row", 20usize))).expect("its step");
        assert!(list.contains(&row.center()), "{row:?} in {list:?}");
    });
}

#[test]
fn a_step_past_the_first_two_hundred_shows_too() {
    run(async |cx| {
        let trek = open(cx);
        let id = at_work(&trek, cx).await;
        let names: Vec<String> = (0..460).map(|i| format!("Page {i}")).collect();
        let at = |on: usize| {
            let state = |ix: usize| match ix.cmp(&on) {
                std::cmp::Ordering::Less => Done,
                std::cmp::Ordering::Equal => Active,
                std::cmp::Ordering::Greater => Pending,
            };
            let steps = (names.iter().enumerate()).map(|(ix, n)| (n.as_str(), state(ix)));
            list(&steps.collect::<Vec<_>>())
        };
        says(&trek, cx, &id, 0, at(230));
        trek.click(cx, "steps-bar-head");
        for on in [230, 231, 299, 300, 459, 199] {
            says(&trek, cx, &id, on as i64, at(on));
            (0..4).for_each(|_| trek.render(cx));
            let list = trek.bounds(cx, "steps-bar-list").expect("the list");
            let row = trek.bounds(cx, ("steps-bar-row", on));
            let row = row.unwrap_or_else(|| panic!("no row for step {on}"));
            assert!(list.contains(&row.center()), "{on}: {row:?} in {list:?}");
        }
        // What isn't drawn is counted, at each end.
        says(&trek, cx, &id, 500, at(230));
        (0..4).for_each(|_| trek.render(cx));
        tab_to(&trek, cx, "Step 231 of 460");
        for (key, row) in [("home", "steps-bar-before"), ("end", "steps-bar-more")] {
            trek.press(cx, key);
            trek.render(cx);
            let list = trek.bounds(cx, "steps-bar-list").unwrap();
            let row = trek.bounds(cx, row).expect("the count");
            assert!(list.contains(&row.center()), "{row:?} in {list:?}");
        }
    });
}

/// A thread whose agent had come to the third of the six in an earlier run, not opened yet, and the
/// store's file.
fn from_before(cx: &mut TestAppContext, name: &str) -> (Trek, String, rusqlite::Connection) {
    let db = new_project(name).join("trek.sqlite");
    let project = new_project("project");
    let store = Store::open(&db).expect("store");
    let t = store
        .create_thread(
            Some(&project),
            mock(),
            None,
            Effort::Medium,
            HandHolding::Auto,
        )
        .expect("thread");
    let mut steps = trek_core::steps::Steps::default();
    steps.apply(&mock().key(), six(2), 0);
    store.set_steps(&t.id, &steps).unwrap();
    let mut settings = settings();
    settings.user_projects.push(project.display().to_string());
    let (ws, root, window) = launch(cx, store, settings);
    let trek = Trek {
        ws,
        root,
        window,
        project,
    };
    trek.render(cx);
    let disk = rusqlite::Connection::open(&db).expect("its file");
    (trek, t.id, disk)
}

fn add(text: &str) -> Change {
    Change::Add(Said {
        id: Some(text.into()),
        text: text.into(),
        state: Pending,
    })
}

#[test]
fn a_list_that_cant_be_read_isnt_written_over() {
    run(async |cx| {
        let (trek, id, disk) = from_before(cx, "steps-unread");
        disk.execute_batch("ALTER TABLE thread_steps RENAME TO away")
            .unwrap();
        says(&trek, cx, &id, 0, add("Seventh"));
        disk.execute_batch("ALTER TABLE away RENAME TO thread_steps")
            .unwrap();
        says(&trek, cx, &id, 1, add("Eighth"));
        let kept = trek.read(cx, |ws, _| ws.store.steps(&id).unwrap().unwrap());
        let words: Vec<&str> = kept.steps.iter().map(|s| s.text.as_str()).collect();
        assert_eq!(words, [&SIX[..], &["Seventh", "Eighth"]].concat());
    });
}

#[test]
fn a_list_that_couldnt_be_saved_is_saved_with_the_transcript() {
    run(async |cx| {
        let (trek, id, disk) = from_before(cx, "steps-unsaved");
        trek.update(cx, |ws, cx| ws.navigate(Route::Thread(id.clone()), cx));
        trek.wait_until(cx, "the thread to be read", |trek, cx| {
            trek.render(cx);
            trek.visible(cx, "steps-bar")
        })
        .await;
        disk.execute_batch(
            "CREATE TRIGGER no BEFORE INSERT ON thread_steps
             BEGIN SELECT RAISE(ABORT, 'disk full'); END;",
        )
        .unwrap();
        says(&trek, cx, &id, 0, six(4));
        disk.execute_batch("DROP TRIGGER no").unwrap();
        trek.update(cx, |ws, cx| ws.persist_now(&id, cx));
        let kept = trek.read(cx, |ws, _| ws.store.steps(&id).unwrap().unwrap());
        assert_eq!(kept.stands(false), trek_core::steps::Stands::Done(4));
    });
}
