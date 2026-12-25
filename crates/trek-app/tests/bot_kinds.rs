//! New bot's kinds and the preview beside them, through the real window: the keys walk the list
//! and the preview follows, the two have the room of the list of bots with a way back to it, and
//! a screen reader is told the groups, the selection and the preview.

mod common;

use common::{Trek, open, run};
use gpui_kit::{SharedString, TestAppContext, px, size};
use trek_app::workspace::Route;
use trek_app::workspace::bots::NewTrekBot;
use trek_core::bots::ROLES;

fn bots(trek: &Trek, cx: &mut TestAppContext, width: f32, height: f32) {
    cx.simulate_window_resize(trek.window, size(px(width), px(height)));
    trek.update(cx, |ws, cx| ws.navigate(Route::Bots, cx));
    trek.render(cx);
}

fn quill(trek: &Trek, cx: &mut TestAppContext) {
    trek.update(cx, |ws, cx| {
        ws.bot_add_trek(
            NewTrekBot {
                name: "Quill".into(),
                role: "Docs and notes".into(),
                agent: Some(common::mock()),
                ..Default::default()
            },
            cx,
        )
        .expect("a bot")
    });
}

fn click(trek: &Trek, cx: &mut TestAppContext, id: &'static str) {
    trek.click(cx, id);
    trek.render(cx);
}

fn press(trek: &Trek, cx: &mut TestAppContext, key: &str) {
    trek.press(cx, key);
    trek.render(cx);
}

/// What a screen reader is given, as JSON.
fn read_out(trek: &Trek, cx: &mut TestAppContext) -> String {
    trek.window(cx, |window, _| window.activate_a11y());
    trek.render(cx);
    trek.render(cx);
    trek.window(cx, |window, _| window.debug_a11y_tree_json())
        .expect("a tree")
}

#[test]
fn the_keys_walk_the_kinds_and_enter_makes_the_one_selected() {
    run(async |cx| {
        let trek = open(cx);
        bots(&trek, cx, 1280., 820.);
        click(&trek, cx, "bots-empty-add");
        assert!(trek.visible(cx, "hire-first") && trek.visible(cx, "hire-preview"));
        let said = read_out(&trek, cx);
        for words in [
            "Kinds of bots",
            "On a schedule",
            "When an email comes in",
            "When you ask",
            "Morning check: Lists what needs you. Good first bot",
            "Morning check, preview",
            "Runs: Every day at 08:30.",
        ] {
            assert!(said.contains(words), "{words}");
        }

        // Weekly summary, and no form until it's asked for.
        press(&trek, cx, "down");
        let said = read_out(&trek, cx);
        assert!(said.contains("Weekly summary, preview"));
        assert!(said.contains("Runs: Fridays at 16:00."));
        assert!(!trek.visible(cx, "hire-go"));
        press(&trek, cx, "enter");
        assert!(trek.visible(cx, "hire-go") && !trek.visible(cx, "hire-kinds"));
        // Back on the list it's the one selected, and the keys go on from it.
        click(&trek, cx, "hire-roles-all");
        assert!(read_out(&trek, cx).contains("Weekly summary, preview"));
        // A press on the preview leaves the keys on the list.
        click(&trek, cx, "hire-preview");
        press(&trek, cx, "up");
        press(&trek, cx, "enter");
        click(&trek, cx, "hire-go");
        let made = trek.read(cx, |ws, _| ws.bots.bots[0].trek.clone().unwrap());
        assert_eq!(made.role, "Morning check");
    });
}

#[test]
fn the_row_the_keys_reach_is_on_screen_in_a_short_window() {
    run(async |cx| {
        let trek = open(cx);
        bots(&trek, cx, 1280., 820.);
        click(&trek, cx, "bots-empty-add");
        for (width, height) in [(1280., 480.), (760., 480.)] {
            bots(&trek, cx, width, height);
            press(&trek, cx, "home");
            let order: Vec<&str> = trek_core::bots::When::ALL
                .into_iter()
                .flat_map(trek_core::bots::roles_when)
                .map(|r| r.key)
                .collect();
            assert_eq!(order.len(), ROLES.len());
            let on_screen = |cx: &mut TestAppContext, key: &str| {
                let page = trek.bounds(cx, "hire-kinds-page").expect("the list");
                let row = (trek.bounds(cx, SharedString::from(format!("hire-role-{key}"))))
                    .unwrap_or_else(|| panic!("{key} isn't drawn at {width}"));
                assert!(
                    row.top() >= page.top() && row.bottom() <= page.bottom(),
                    "{key} at {width}: {row:?} in {page:?}"
                );
            };
            for key in &order {
                on_screen(cx, key);
                press(&trek, cx, "down");
            }
            for key in order.iter().rev() {
                on_screen(cx, key);
                press(&trek, cx, "up");
            }
        }
    });
}

#[test]
fn the_kinds_have_the_room_of_the_list_of_bots_and_go_back_to_it() {
    run(async |cx| {
        let trek = open(cx);
        quill(&trek, cx);
        bots(&trek, cx, 1280., 820.);
        assert!(trek.visible(cx, "bot-list"));
        click(&trek, cx, "bot-add");
        assert!(!trek.visible(cx, "bot-list"));
        assert!(trek.visible(cx, "hire-kinds") && trek.visible(cx, "hire-preview"));
        click(&trek, cx, "hire-back");
        assert!(trek.visible(cx, "bot-list") && !trek.visible(cx, "bots-hire"));
        click(&trek, cx, "bot-add");
        press(&trek, cx, "escape");
        assert!(trek.visible(cx, "bot-list") && !trek.visible(cx, "bots-hire"));
        // The list is one Tab stop: the next is Make this bot, not a row.
        click(&trek, cx, "bot-add");
        press(&trek, cx, "down");
        press(&trek, cx, "tab");
        press(&trek, cx, "shift-tab");
        press(&trek, cx, "down");
        assert!(read_out(&trek, cx).contains("Release scout, preview"));
        // Space presses a button, and does nothing on the list.
        press(&trek, cx, "space");
        assert!(!trek.visible(cx, "hire-go"));
        press(&trek, cx, "tab");
        press(&trek, cx, "space");
        assert!(trek.visible(cx, "hire-go"));
        click(&trek, cx, "hire-roles-all");
        press(&trek, cx, "escape");

        // Without room for both, the preview opens from the list: Enter, and Escape goes back.
        bots(&trek, cx, 760., 480.);
        if !trek.visible(cx, "bot-add") {
            click(&trek, cx, "bot-list-open");
        }
        click(&trek, cx, "bot-add");
        assert!(trek.visible(cx, "hire-kinds") && !trek.visible(cx, "hire-preview"));
        press(&trek, cx, "down");
        press(&trek, cx, "enter");
        assert!(trek.visible(cx, "hire-preview") && !trek.visible(cx, "hire-kinds"));
        press(&trek, cx, "escape");
        assert!(trek.visible(cx, "hire-kinds"));
        press(&trek, cx, "enter");
        press(&trek, cx, "enter");
        assert!(trek.visible(cx, "hire-go"));
        click(&trek, cx, "hire-roles-all");
        click(&trek, cx, "hire-back");
        assert!(trek.visible(cx, "bot-list") && !trek.visible(cx, "bots-hire"));
    });
}

#[test]
fn make_this_bot_shows_without_scrolling_in_the_smallest_window() {
    run(async |cx| {
        let trek = open(cx);
        bots(&trek, cx, 1280., 820.);
        click(&trek, cx, "bots-empty-add");
        for (width, alone) in [(1280., false), (760., true)] {
            bots(&trek, cx, width, 480.);
            press(&trek, cx, "home");
            for at in 0..ROLES.len() {
                if alone {
                    press(&trek, cx, "enter");
                }
                let page = trek.bounds(cx, "hire-preview").expect("the preview");
                let make = trek.bounds(cx, "hire-make").expect("the button");
                assert!(
                    make.top() >= page.top() && make.bottom() <= page.bottom(),
                    "kind {at} at {width}: {make:?} in {page:?}"
                );
                if alone {
                    press(&trek, cx, "escape");
                }
                press(&trek, cx, "down");
            }
        }
    });
}

#[test]
fn the_kind_selected_is_on_screen_whenever_the_list_opens() {
    run(async |cx| {
        let trek = open(cx);
        quill(&trek, cx);
        let on_screen = |cx: &mut TestAppContext, key: &str| {
            trek.render(cx);
            let page = trek.bounds(cx, "hire-kinds-page").expect("the list");
            let row = trek
                .bounds(cx, SharedString::from(format!("hire-role-{key}")))
                .expect("the row");
            assert!(
                row.top() >= page.top() && row.bottom() <= page.bottom(),
                "{key}: {row:?} in {page:?}"
            );
        };
        // Walked with the preview in the list's place.
        bots(&trek, cx, 760., 480.);
        if !trek.visible(cx, "bot-add") {
            click(&trek, cx, "bot-list-open");
        }
        click(&trek, cx, "bot-add");
        for (keys, at) in [("end", "own"), ("home", "brief")] {
            press(&trek, cx, "enter");
            press(&trek, cx, keys);
            press(&trek, cx, "escape");
            on_screen(cx, at);
        }
        // Back from a form, and then opened again from the start.
        press(&trek, cx, "end");
        press(&trek, cx, "enter");
        press(&trek, cx, "enter");
        click(&trek, cx, "hire-roles-all");
        on_screen(cx, "own");
        press(&trek, cx, "up");
        press(&trek, cx, "enter");
        press(&trek, cx, "enter");
        click(&trek, cx, "hire-go");
        click(&trek, cx, "bot-list-open");
        click(&trek, cx, "bot-add");
        on_screen(cx, "brief");
    });
}
