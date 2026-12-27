//! Bots in a 720-wide window with a tool docked beside it: the list of bots and a page don't both
//! fit, so one of them has all of the room (`bots/fold.rs`), and everything in it stays inside.

mod common;

use common::{Trek, open, run};
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{Bounds, ElementId, Pixels, SharedString, TestAppContext, px, size};
use trek_app::workspace::PanelTool;
use trek_app::workspace::bots::NewTrekBot;
use trek_core::bots::{Platform, fake};
use trek_core::staff::bus::Member;

fn bot(trek: &Trek, cx: &mut TestAppContext, name: &str, role: &str) -> String {
    trek.update(cx, |ws, cx| {
        ws.bot_add_trek(
            NewTrekBot {
                name: name.into(),
                role: role.into(),
                agent: Some(common::mock()),
                ..Default::default()
            },
            cx,
        )
        .expect("a bot")
    })
}

/// The window `width` wide, the Browser docked in it, and Bots on screen.
fn docked(trek: &Trek, cx: &mut TestAppContext, width: f32) {
    cx.simulate_window_resize(trek.window, size(px(width), px(900.)));
    let panel = cx.read(|cx| trek.root.read(cx).right_panel.clone());
    trek.window(cx, |window, cx| {
        panel.update(cx, |p, cx| p.open_tool(PanelTool::Browser, window, cx))
    });
    trek.update(cx, |ws, cx| ws.open_bots(cx));
    settle(trek, cx);
}

/// One frame, and no more: a page squeezed for a frame beside the list would break a terminal's
/// lines to that width for good.
fn settle(trek: &Trek, cx: &mut TestAppContext) {
    trek.render(cx);
}

fn click(trek: &Trek, cx: &mut TestAppContext, id: impl Into<ElementId>) {
    trek.click(cx, id);
    settle(trek, cx);
}

/// Scrolls `page` down until the whole of `id` is on screen (a press lands on its middle), and all
/// of the page fits on the way there.
fn reach(trek: &Trek, cx: &mut TestAppContext, page: &'static str, id: &'static str) {
    for _ in 0..40 {
        let drawn = trek.bounds(cx, page).expect("the page");
        if (trek.bounds(cx, id))
            .is_some_and(|b| b.top() >= drawn.top() && b.bottom() <= drawn.bottom())
        {
            return;
        }
        trek.window(cx, |window, cx| {
            let down = gpui_kit::point(px(0.), px(-160.));
            window.scroll(page, gpui_kit::ScrollDelta::Pixels(down), cx)
        });
        settle(trek, cx);
        fits(trek, cx, page);
    }
    panic!("{id} isn't in {page}");
}

/// `page` scrolled back to its start.
fn top(trek: &Trek, cx: &mut TestAppContext, page: &'static str) {
    trek.window(cx, |window, cx| {
        let up = gpui_kit::point(px(0.), px(9000.));
        window.scroll(page, gpui_kit::ScrollDelta::Pixels(up), cx)
    });
    settle(trek, cx);
}

/// Back to the list, as a person gets there.
fn list(trek: &Trek, cx: &mut TestAppContext) {
    click(trek, cx, "bot-list-open");
    fits(trek, cx, "bot-list");
}

/// The list, then `row` of it.
fn pick(trek: &Trek, cx: &mut TestAppContext, row: String) {
    list(trek, cx);
    click(trek, cx, SharedString::from(row));
}

/// What the workspace opened (an alert, a palette row), drawn.
fn opened(trek: &Trek, cx: &mut TestAppContext, page: &'static str) {
    settle(trek, cx);
    fits(trek, cx, page);
}

/// `page` has the whole of Bots, and nothing in it runs out at the sides.
fn fits(trek: &Trek, cx: &mut TestAppContext, page: &'static str) {
    let pane = trek.bounds(cx, "bots").expect("Bots is on screen");
    assert!(
        pane.size.width > px(340.) && pane.size.width < px(400.),
        "a tool is docked beside it: {pane:?}"
    );
    let drawn = (trek.bounds(cx, page)).unwrap_or_else(|| panic!("{page} isn't on screen"));
    assert!(
        drawn.left() <= pane.left() + px(1.) && drawn.right() >= pane.right() - px(1.),
        "{page} has the whole of Bots: {drawn:?} in {pane:?}"
    );
    if page != "bot-list" {
        assert!(!trek.visible(cx, "bot-list"), "the list beside {page}");
    }
    let out = trek.window(cx, |window, _| {
        let bots = ElementId::from("bots");
        let mut out: Vec<(String, Bounds<Pixels>)> =
            gpui_kit::base::test_support::snapshots(window)
                .into_iter()
                .filter(|e| e.path().contains(&bots))
                .filter(|e| {
                    let b = e.bounds();
                    b.left() < pane.left() - px(0.5) || b.right() > pane.right() + px(0.5)
                })
                .map(|e| (format!("{:?}", e.path().last().unwrap()), e.bounds()))
                .collect();
        out.sort_by(|a, b| a.0.cmp(&b.0));
        out
    });
    assert!(out.is_empty(), "{page} runs out of {pane:?}: {out:#?}");
}

/// What's written in has room for words, not for a letter a line.
fn writes(trek: &Trek, cx: &mut TestAppContext, composer: &'static str) {
    let wide = trek.bounds(cx, composer).expect("a composer").size.width;
    assert!(wide > px(300.), "{composer} is {wide:?} wide");
}

#[test]
fn every_page_fits_beside_a_docked_tool() {
    run(async |cx| {
        let trek = open(cx);
        let maple = bot(&trek, cx, "Maple", "Morning check");
        let quill = bot(
            &trek,
            cx,
            "Quill",
            "Docs, notes and whatever else is written down",
        );
        let wren = bot(&trek, cx, "Wren", "Sources and facts");
        docked(&trek, cx, 720.);

        // A bot's page, with every button of its header, and its settings.
        pick(&trek, cx, format!("bot-row-{quill}"));
        fits(&trek, cx, "bot-chat");
        writes(&trek, cx, "bot-composer");
        for button in ["bot-browser", "bot-new-chat", "bot-settings-open"] {
            assert!(trek.visible(cx, button), "{button}");
        }
        click(&trek, cx, "bot-header");
        fits(&trek, cx, "bot-settings");
        for field in ["bot-rule-input", "memory-add"] {
            reach(&trek, cx, "bot-settings", field);
            writes(&trek, cx, field);
        }
        click(&trek, cx, "bot-settings-close");

        // A bot in Telegram with nobody paired yet: the card to pair with has both its buttons.
        let helper = trek.update(cx, |ws, cx| {
            ws.bots_stand_in(Platform::Telegram, fake::Telegram::default().arc());
            let remote = trek_core::bots::Remote {
                id: fake::BOT_ID.to_string(),
                name: "Trek Helper".into(),
                detail: "@trek_helper_bot".into(),
                conversation: None,
            };
            ws.bot_add(
                Platform::Telegram,
                &fake::telegram_token(),
                None,
                Some(remote),
                "",
                None,
                cx,
            )
            .expect("a Telegram bot")
        });
        trek.update(cx, |ws, cx| ws.open_bot(&helper, cx));
        opened(&trek, cx, "bot-chat");
        let card = trek.bounds(cx, "bot-pair-card").expect("the pairing card");
        for button in ["bot-pair-open", "bot-pair-copy"] {
            let of = trek.bounds(cx, button).expect("its button");
            assert!(of.right() <= card.right(), "{button} {of:?} in {card:?}");
        }

        // A group, and its settings.
        trek.update(cx, |ws, cx| {
            let of = vec![maple.clone(), quill.clone(), wren.clone()];
            ws.group_add("Launch notes", of, Some(maple.clone()), cx)
        })
        .expect("a group");
        opened(&trek, cx, "group-chat");
        writes(&trek, cx, "group-composer");
        for control in [
            ("group-member", 2usize).into(),
            "group-settings-open".into(),
        ] {
            let control: ElementId = control;
            assert!(trek.visible(cx, control.clone()), "{control:?}");
        }
        click(&trek, cx, "group-settings-open");
        fits(&trek, cx, "bots-group-form");
        click(&trek, cx, "group-remove");
        fits(&trek, cx, "bots-group-form");
        click(&trek, cx, "group-cancel");

        // New bot, with a role picked, and Connect for each kind.
        list(&trek, cx);
        click(&trek, cx, "bot-add");
        fits(&trek, cx, "bots-hire");
        // The kinds alone, then the one pressed in their place.
        reach(&trek, cx, "hire-kinds-page", "hire-connect");
        assert!(!trek.visible(cx, "hire-preview"));
        top(&trek, cx, "hire-kinds-page");
        reach(&trek, cx, "hire-kinds-page", "hire-role-docs");
        click(&trek, cx, "hire-role-docs");
        fits(&trek, cx, "bots-hire");
        assert!(trek.visible(cx, "hire-preview") && !trek.visible(cx, "hire-kinds"));
        click(&trek, cx, "hire-kinds-back");
        fits(&trek, cx, "bots-hire");
        assert!(!trek.visible(cx, "hire-preview"));
        click(&trek, cx, "hire-role-docs");
        reach(&trek, cx, "hire-preview", "hire-make");
        click(&trek, cx, "hire-make");
        fits(&trek, cx, "bots-hire");
        reach(&trek, cx, "bots-hire", "hire-connect");
        click(&trek, cx, "hire-connect");
        for kind in ["telegram", "mausbot", "openai", "grokbot"] {
            fits(&trek, cx, "bot-add-flow");
            click(
                &trek,
                cx,
                SharedString::from(format!("add-platform-{kind}")),
            );
            fits(&trek, cx, "bot-add-flow");
            assert!(trek.visible(cx, "add-check"), "{kind}");
            click(&trek, cx, "add-back");
        }

        // Muse: its page, and its settings in the page's place.
        click(&trek, cx, "add-platform-muse");
        fits(&trek, cx, "muse-page");
        click(&trek, cx, "bot-settings-open");
        fits(&trek, cx, "bot-settings");
        click(&trek, cx, "bot-settings-close");
        fits(&trek, cx, "muse-page");
        list(&trek, cx);
    });
}

#[test]
fn staff_fits_beside_a_docked_tool() {
    run(async |cx| {
        let trek = open(cx);
        let ids = ["Maple", "Quill", "Wren"].map(|name| bot(&trek, cx, name, "Everyday tasks"));
        let scout = trek.update(cx, |ws, cx| {
            ws.bots_stand_in(Platform::GrokBot, fake::GrokBot::new().arc());
            let hook = "https://api2.cursor.sh/automations/webhook/abc";
            let id = ws
                .bot_add(
                    Platform::GrokBot,
                    "routine-key",
                    Some(hook.into()),
                    None,
                    "Scout",
                    None,
                    cx,
                )
                .expect("a routine");
            ws.bot_replies_on(&id, "https://trek-replies.ada.workers.dev", cx)
                .expect("replies on");
            id
        });
        docked(&trek, cx, 720.);
        pick(&trek, cx, "staff-row".into());
        fits(&trek, cx, "staff-start");
        click(&trek, cx, "staff-choose");
        fits(&trek, cx, "staff-form");

        let members = (ids.iter().chain([&scout]))
            .map(|id| Member {
                bot: id.clone(),
                role: "Everyday tasks".into(),
            })
            .collect();
        trek.update(cx, |ws, cx| ws.staff_set(&ids[0], members, cx))
            .expect("a staff");
        trek.update(cx, |ws, cx| ws.open_staff(cx));
        opened(&trek, cx, "staff");
        writes(&trek, cx, "staff-composer");

        // One at work, and one that waits for an OK: each row's buttons are there.
        let ask = "mock:staff Wren=mock:long 600s | Scout=Look for public posts about signing";
        let asked = trek
            .update(cx, |ws, cx| ws.staff_ask(ask, cx))
            .expect("a request");
        trek.wait(cx, "both tasks", |ws| {
            ws.staff()
                .request(&asked)
                .is_some_and(|r| r.tasks.len() == 2)
        })
        .await;
        opened(&trek, cx, "staff");
        for button in ["staff-pause", "staff-settings"] {
            assert!(trek.visible(cx, button), "{button}");
        }
        click(&trek, cx, ("staff-tab", 1usize));
        fits(&trek, cx, "staff");
        click(&trek, cx, "staff-settings");
        fits(&trek, cx, "staff-form");
        click(&trek, cx, "staff-cancel");
        list(&trek, cx);
    });
}

/// With room for both there's no button, and a window made narrower goes to the page, not to
/// wherever the list was asked for last.
#[test]
fn with_room_the_list_and_the_page_are_side_by_side() {
    run(async |cx| {
        let trek = open(cx);
        let wren = bot(&trek, cx, "Wren", "Sources and facts");
        docked(&trek, cx, 720.);
        list(&trek, cx);
        let side_by_side = |trek: &Trek, cx: &mut TestAppContext| {
            cx.simulate_window_resize(trek.window, size(px(1700.), px(900.)));
            settle(trek, cx);
            let (list, page) = (
                trek.bounds(cx, "bot-list").expect("the list"),
                trek.bounds(cx, "bot-chat").expect("the page"),
            );
            assert_eq!(list.size.width, px(300.));
            assert!(page.left() >= list.right() && page.size.width >= px(380.));
            assert!(!trek.visible(cx, "bot-list-open"));
        };
        side_by_side(&trek, cx);
        cx.simulate_window_resize(trek.window, size(px(720.), px(900.)));
        settle(&trek, cx);
        fits(&trek, cx, "bot-chat");

        // Opened from elsewhere, the bot is what shows, not the list that was up.
        list(&trek, cx);
        trek.update(cx, |ws, cx| ws.open_bot(&wren, cx));
        opened(&trek, cx, "bot-chat");
        // And its message box has the keys.
        trek.type_text(cx, "mock:say Hello.");
        trek.press(cx, "enter");
        settle(&trek, cx);
        let sent = trek.read(cx, |ws, _| {
            let made = ws.bot(&wren).and_then(|b| b.trek.clone());
            made.is_some_and(|t| !t.threads.is_empty())
        });
        assert!(sent, "typed in its chat");
    });
}

/// A chat with the list in its place isn't being looked at: what's new in it stays new.
#[test]
fn a_chat_behind_the_list_isnt_seen() {
    run(async |cx| {
        let trek = open(cx);
        let wren = bot(&trek, cx, "Wren", "Sources and facts");
        docked(&trek, cx, 720.);
        list(&trek, cx);
        trek.update(cx, |ws, cx| {
            ws.bot_send(&wren, None, "mock:say Done.".into(), vec![], cx)
        });
        let new = |trek: &Trek, cx: &TestAppContext| {
            trek.read(cx, |ws, _| {
                ws.bot_unread(ws.bot(&wren).unwrap(), &ws.threads_calling())
            })
        };
        trek.wait(cx, "its answer", |ws| {
            ws.bot_unread(ws.bot(&wren).unwrap(), &ws.threads_calling()) > 0
        })
        .await;
        settle(&trek, cx);
        assert_eq!(new(&trek, cx), 1, "the list says so");
        click(&trek, cx, SharedString::from(format!("bot-row-{wren}")));
        fits(&trek, cx, "bot-chat");
        assert_eq!(new(&trek, cx), 0, "and looking at it is seeing it");
    });
}

/// No bots yet, in the smallest window with the sidebar open: the four to begin with keep a
/// width to read, and the page scrolls from the characters at its top to the buttons at its
/// end.
#[test]
fn the_page_with_no_bots_scrolls_in_the_smallest_window() {
    run(async |cx| {
        let trek = open(cx);
        cx.simulate_window_resize(trek.window, size(px(760.), px(480.)));
        trek.update(cx, |ws, cx| ws.open_bots(cx));
        settle(&trek, cx);
        let page = trek.bounds(cx, "bots-empty-page").expect("the page");
        let row = trek.bounds(cx, "bots-lineup").expect("the characters");
        assert!(row.top() >= page.top(), "{row:?} starts in {page:?}");
        let card = trek.bounds(cx, "bots-start-brief").expect("a card");
        assert!(card.size.width > px(250.), "a card is {card:?}");
        for _ in 0..20 {
            if (trek.bounds(cx, "bots-empty-connect")).is_some_and(|b| b.bottom() <= page.bottom())
            {
                return;
            }
            trek.window(cx, |window, cx| {
                let down = gpui_kit::point(px(0.), px(-160.));
                window.scroll("bots-empty-page", gpui_kit::ScrollDelta::Pixels(down), cx)
            });
            settle(&trek, cx);
        }
        panic!("the buttons aren't reached in {page:?}");
    });
}
