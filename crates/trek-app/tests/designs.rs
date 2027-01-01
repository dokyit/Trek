//! Designs: a board of screens, walked with the arrow keys. What's done to it is undone, what's
//! taken off it is kept, and it's as it was after Trek is opened again.

mod common;

use common::{Trek, open, run};
use gpui_kit::accesskit::Role;
use gpui_kit::{Entity, SharedString, TestAppContext, px};
use trek_app::designs::DesignsView;
use trek_app::workspace::{Route, Scope};
use trek_core::designs::{self, Board, Frame, Kind, style, walk, work};
use trek_core::{Effort, HandHolding};
use trek_remote as tr;

/// Three pages in a row and a phone's under the middle one, on disk.
fn a_board() {
    let mut kept = designs::create_in(&designs::designs_dir(), "Museum").unwrap();
    let row = ["Home", "Tickets", "Visit"];
    for (n, name) in row.iter().enumerate() {
        let mut f = Frame::new(format!("f{n}"), name, Kind::Web, (1440., 900.));
        f.x = n as f32 * (1440. + designs::GAP);
        kept.board.frames.push(f);
    }
    let mut phone = Frame::new("f3".into(), "Tickets on a phone", Kind::Phone, (390., 844.));
    (phone.x, phone.y) = (1440. + designs::GAP + 500., 1200.);
    kept.board.frames.push(phone);
    for f in &kept.board.frames {
        let png = a_png(f.w as u32, f.h as u32);
        designs::keep_pictures(&kept.dir, &f.id, &png, &png).unwrap();
    }
    designs::save(&kept).unwrap();
}

fn a_png(w: u32, h: u32) -> Vec<u8> {
    let picture = image::RgbaImage::from_pixel(w, h, image::Rgba([90, 140, 220, 255]));
    let mut png = std::io::Cursor::new(vec![]);
    picture.write_to(&mut png, image::ImageFormat::Png).unwrap();
    png.into_inner()
}

fn view(trek: &Trek, cx: &TestAppContext) -> Entity<DesignsView> {
    cx.read(|cx| trek.root.read(cx).designs.clone())
}

/// How many requests are being done.
fn at_work(trek: &Trek, cx: &TestAppContext) -> usize {
    let view = view(trek, cx);
    cx.read(|cx| view.read(cx).at_work())
}

fn show(cx: &mut TestAppContext) -> Trek {
    let trek = open(cx);
    trek.update(cx, |ws, cx| ws.navigate(Route::Designs, cx));
    trek.render(cx);
    trek
}

/// The screen with the keyboard.
fn is_open(trek: &Trek, cx: &TestAppContext) -> bool {
    let view = view(trek, cx);
    cx.read(|cx| view.read(cx).is_open())
}

fn at(trek: &Trek, cx: &TestAppContext) -> String {
    let view = view(trek, cx);
    cx.read(|cx| view.read(cx).picked_names().last().cloned())
        .unwrap_or_default()
}

/// As long as it takes for the keys to be the board's again after words were sent.
fn a_moment(cx: &mut TestAppContext) {
    cx.background_executor
        .advance_clock(std::time::Duration::from_millis(750));
}

/// The board on disk, once what was done is saved.
fn saved(trek: &Trek, cx: &mut TestAppContext, is: impl Fn(&Board) -> bool) -> Board {
    for _ in 0..400 {
        cx.run_until_parked();
        let board = designs::list_in(&designs::designs_dir()).remove(0).board;
        if is(&board) {
            return board;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    trek.render(cx);
    panic!(
        "never saved: {:?}",
        designs::list_in(&designs::designs_dir())
    );
}

#[test]
fn its_row_leads_to_it_and_leaves_nothing_until_its_opened() {
    run(async |cx| {
        let trek = open(cx);
        trek.render(cx);
        assert!(!designs::designs_dir().exists(), "no folder of its own yet");
        trek.click(cx, "open-designs");
        trek.render(cx);
        assert!(trek.read(cx, |ws, _| ws.route == Route::Designs));
        assert!(trek.visible(cx, "designs-empty"));
    });
}

#[test]
fn arrows_walk_it_and_return_opens_one_and_goes_back() {
    run(async |cx| {
        a_board();
        let trek = show(cx);
        assert_eq!(at(&trek, cx), "Home");
        trek.press(cx, "right");
        assert_eq!(at(&trek, cx), "Tickets");
        trek.press(cx, "down");
        assert_eq!(at(&trek, cx), "Tickets on a phone");
        // Back up to where it came from, not to whichever is nearest.
        trek.press(cx, "up");
        assert_eq!(at(&trek, cx), "Tickets");
        trek.press(cx, "right");
        trek.press(cx, "right");
        assert_eq!(at(&trek, cx), "Visit", "nothing further on: it stays");
        trek.press(cx, "enter");
        trek.render(cx);
        assert!(is_open(&trek, cx));
        trek.press(cx, "left");
        assert_eq!(at(&trek, cx), "Tickets", "still open, on the next one");
        assert!(is_open(&trek, cx));
        trek.press(cx, "escape");
        trek.render(cx);
        assert!(!is_open(&trek, cx));
        assert_eq!(at(&trek, cx), "Tickets");
    });
}

#[test]
fn what_is_archived_is_kept_and_undone() {
    run(async |cx| {
        a_board();
        let trek = show(cx);
        trek.press(cx, "right");
        trek.press(cx, "backspace");
        let board = saved(&trek, cx, |b| b.frames.len() == 3);
        assert_eq!(board.archived.len(), 1);
        assert_eq!(board.archived[0].name, "Tickets");
        let kept = designs::list_in(&designs::designs_dir()).remove(0);
        assert!(
            designs::base(&kept.dir, "f1").exists(),
            "its picture is still there"
        );
        trek.press(cx, "secondary-z");
        saved(&trek, cx, |b| b.frames.len() == 4 && b.archived.is_empty());
        assert_eq!(
            at(&trek, cx),
            "Tickets",
            "undo goes to what it brought back"
        );
        trek.press(cx, "secondary-shift-z");
        saved(&trek, cx, |b| b.frames.len() == 3);
    });
}

// A folder's time can only be set this way there.
#[cfg(unix)]
#[test]
fn a_board_thats_opened_loses_the_steps_its_pages_were_drawn_in() {
    run(async |cx| {
        a_board();
        let dir = designs::list_in(&designs::designs_dir()).remove(0).dir;
        let hours = std::time::Duration::from_secs(5 * 60 * 60);
        for id in ["f0", "step1", "step2"] {
            designs::keep_pictures(&dir, id, b"base", b"small").unwrap();
            let folder = std::fs::File::open(dir.join("frames").join(id)).unwrap();
            let then = std::time::SystemTime::now() - hours;
            folder.set_modified(then).unwrap();
        }
        designs::keep_pictures(&dir, "coming", b"base", b"small").unwrap();
        show(cx);
        for _ in 0..400 {
            cx.run_until_parked();
            if !designs::base(&dir, "step1").exists() && !designs::base(&dir, "step2").exists() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let there = |id: &str| designs::base(&dir, id).exists();
        assert!(!there("step1") && !there("step2"));
        assert!(there("f0"), "it's on the board, however old");
        assert!(there("coming"), "the board may be about to name it");
    });
}

#[test]
fn a_held_nudge_is_one_step_to_undo() {
    run(async |cx| {
        a_board();
        let trek = show(cx);
        for _ in 0..3 {
            trek.press(cx, "alt-down");
        }
        let y = |b: &Board| b.frame("f0").unwrap().y;
        saved(&trek, cx, |b| y(b) == 120.);
        trek.press(cx, "secondary-z");
        saved(&trek, cx, |b| y(b) == 0.);
    });
}

#[test]
fn several_are_picked_with_shift_and_esc_takes_them_back_to_one() {
    run(async |cx| {
        a_board();
        let trek = show(cx);
        let picked = |cx: &TestAppContext| {
            let view = view(&trek, cx);
            cx.read(|cx| view.read(cx).picked_names())
        };
        trek.press(cx, "shift-right");
        trek.press(cx, "shift-right");
        assert_eq!(picked(cx), ["Home", "Tickets", "Visit"]);
        trek.press(cx, "shift-left");
        assert_eq!(
            picked(cx),
            ["Home", "Tickets"],
            "back takes the last one off"
        );
        trek.press(cx, "escape");
        assert_eq!(picked(cx), ["Tickets"]);
    });
}

#[test]
fn a_pasted_picture_goes_beside_the_picked_screen() {
    run(async |cx| {
        a_board();
        let trek = show(cx);
        let mut png = std::io::Cursor::new(vec![]);
        image::RgbaImage::from_pixel(390, 844, image::Rgba([20, 20, 20, 255]))
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        cx.write_to_clipboard(gpui_kit::ClipboardItem {
            entries: vec![gpui_kit::ClipboardEntry::Image(
                gpui_kit::Image::from_bytes(gpui_kit::ImageFormat::Png, png.into_inner()),
            )],
        });
        trek.press(cx, "secondary-v");
        let board = saved(&trek, cx, |b| b.frames.len() == 5);
        assert_eq!(at(&trek, cx), "Pasted picture");
        let new = board.frames.last().unwrap();
        for f in &board.frames[..4] {
            let clear = new.x >= f.x + f.w
                || new.x + new.w <= f.x
                || new.y >= f.y + f.h
                || new.y + new.h <= f.y;
            assert!(clear, "it covers {}", f.name);
        }
    });
}

#[test]
fn finding_one_goes_to_it_and_its_new_name_is_kept() {
    run(async |cx| {
        a_board();
        let trek = show(cx);
        trek.press(cx, "secondary-f");
        trek.render(cx);
        trek.type_text(cx, "visit");
        trek.render(cx);
        assert_eq!(at(&trek, cx), "Visit");
        trek.press(cx, "enter");
        trek.render(cx);
        assert!(!trek.visible(cx, "designs-asks"));
        trek.press(cx, "f2");
        trek.render(cx);
        trek.type_text(cx, "Plan a visit");
        trek.press(cx, "enter");
        saved(&trek, cx, |b| b.frame("f2").unwrap().name == "Plan a visit");
    });
}

#[test]
fn tab_reads_the_board_and_then_goes_on_to_the_window() {
    run(async |cx| {
        a_board();
        let trek = show(cx);
        for name in ["Tickets", "Visit", "Tickets on a phone"] {
            trek.press(cx, "tab");
            assert_eq!(at(&trek, cx), name);
        }
        trek.press(cx, "shift-tab");
        assert_eq!(at(&trek, cx), "Visit");
        trek.press(cx, "tab");
        trek.press(cx, "tab");
        assert_eq!(at(&trek, cx), "Tickets on a phone", "the last one stays");
        // The keyboard has left for the strip: an arrow isn't the board's now.
        trek.press(cx, "up");
        assert_eq!(at(&trek, cx), "Tickets on a phone");
    });
}

#[test]
fn a_name_goes_to_the_screen_it_was_asked_for() {
    run(async |cx| {
        a_board();
        let trek = show(cx);
        trek.press(cx, "f2");
        trek.render(cx);
        trek.type_text(cx, "Front page");
        // Another is picked before Return, as one that comes in from the Browser is.
        let view = view(&trek, cx);
        view.update(cx, |v, cx| v.step_to(walk::Dir::Right, false, cx));
        trek.press(cx, "enter");
        let board = saved(&trek, cx, |b| b.frame("f0").unwrap().name == "Front page");
        assert_eq!(board.frame("f1").unwrap().name, "Tickets");
    });
}

#[test]
fn going_to_the_board_thats_open_keeps_its_undo() {
    run(async |cx| {
        a_board();
        let trek = show(cx);
        trek.press(cx, "alt-right");
        trek.press(cx, "g");
        trek.render(cx);
        trek.press(cx, "enter");
        trek.render(cx);
        assert!(!trek.visible(cx, "designs-menu"));
        saved(&trek, cx, |b| b.frame("f0").unwrap().x == 40.);
        trek.press(cx, "secondary-z");
        saved(&trek, cx, |b| b.frame("f0").unwrap().x == 0.);
    });
}

#[test]
fn letters_open_their_menus_and_arrows_walk_them() {
    run(async |cx| {
        a_board();
        let trek = show(cx);
        trek.press(cx, "n");
        trek.render(cx);
        assert!(trek.visible(cx, "designs-menu"));
        // The arrows are the menu's while it's open.
        trek.press(cx, "down");
        trek.press(cx, "tab");
        assert_eq!(at(&trek, cx), "Home");
        trek.press(cx, "escape");
        trek.render(cx);
        assert!(!trek.visible(cx, "designs-menu"));
        trek.press(cx, "right");
        assert_eq!(at(&trek, cx), "Tickets");
        trek.press(cx, "?");
        trek.render(cx);
        assert!(trek.visible(cx, "designs-shortcuts"));
        trek.press(cx, "escape");
        trek.render(cx);
        assert!(!trek.visible(cx, "designs-shortcuts"));
    });
}

#[test]
fn a_menu_longer_than_its_room_follows_the_arrows() {
    run(async |cx| {
        for n in 0..14 {
            designs::create_in(&designs::designs_dir(), &format!("Other {n:02}")).unwrap();
        }
        // The first by name is open, and it has screens: an empty one has the keyboard in its box.
        a_board();
        let trek = show(cx);
        trek.press(cx, "g");
        trek.render(cx);
        // The boards, and what can be done with them.
        let last = 14 + 1 + 4 - 1;
        let in_sight = |trek: &Trek, cx: &mut TestAppContext| {
            let menu = trek.bounds(cx, "designs-menu").unwrap();
            let row = trek.bounds(cx, ("designs-menu", last));
            row.is_some_and(|r| r.bottom() <= menu.bottom() && r.top() >= menu.top())
        };
        assert!(!in_sight(&trek, cx), "there are more than fit");
        let at = view(&trek, cx);
        for _ in 0..last + 1 {
            let on = cx.read(|cx| at.read(cx).menu_row());
            if on == Some(last) {
                break;
            }
            trek.press(cx, "down");
        }
        trek.render(cx);
        trek.render(cx);
        assert!(in_sight(&trek, cx));
    });
}

#[test]
fn a_new_board_has_the_keyboard_in_its_box() {
    run(async |cx| {
        a_board();
        let trek = show(cx);
        trek.press(cx, "g");
        trek.render(cx);
        // The board that's open, New page, Find a page, New board.
        for _ in 0..3 {
            trek.press(cx, "down");
        }
        trek.press(cx, "enter");
        trek.render(cx);
        assert!(trek.visible(cx, "designs-empty"));
        trek.type_text(cx, "A bakery");
        assert_eq!(written(&trek, cx), ("A bakery".into(), true));
    });
}

#[test]
fn an_empty_board_says_how_to_begin() {
    run(async |cx| {
        let trek = show(cx);
        trek.render(cx);
        assert!(trek.visible(cx, "designs-empty"));
        trek.press(cx, "right");
        trek.press(cx, "enter");
        trek.press(cx, "backspace");
        trek.render(cx);
        assert!(trek.visible(cx, "designs-empty"));
        // There's nothing to walk: what's typed is what to design.
        trek.type_text(cx, "A bakery");
        assert_eq!(written(&trek, cx), ("A bakery".into(), true));
        // Also when it's come back to.
        for to in [Route::Notes, Route::Designs] {
            trek.update(cx, |ws, cx| ws.navigate(to, cx));
            trek.render(cx);
        }
        trek.type_text(cx, "’s home");
        assert_eq!(written(&trek, cx), ("A bakery’s home".into(), true));
    });
}

#[test]
fn an_empty_board_is_begun_with_one_of_three_by_keyboard_or_mouse() {
    run(async |cx| {
        let trek = show(cx);
        trek.render(cx);
        for row in [
            "designs-start-web",
            "designs-start-phone",
            "designs-start-three",
        ] {
            assert!(trek.visible(cx, row), "{row}");
        }
        assert!(trek.visible(cx, "designs-from-browser") && trek.visible(cx, "designs-pick-files"));
        // There are no pages to list yet.
        assert!(!trek.visible(cx, "designs-pages") && !trek.visible(cx, "designs-pages-folded"));
        // Up from the box is what one begins with; down is the box again.
        trek.press(cx, "up");
        trek.press(cx, "down");
        assert_eq!(written(&trek, cx), (String::new(), true));
        // Once something is written, an arrow is the box's own.
        trek.type_text(cx, "A");
        trek.press(cx, "up");
        assert_eq!(written(&trek, cx), ("A".into(), true));
        trek.press(cx, "secondary-a");
        trek.press(cx, "backspace");
        for key in ["up", "right", "right", "right", "left", "left", "enter"] {
            trek.press(cx, key);
        }
        trek.render(cx);
        assert_eq!(at(&trek, cx), "New page");
        assert!(!trek.visible(cx, "designs-empty"));
        let board = saved(&trek, cx, |b| b.frames.len() == 1);
        assert_eq!(board.name, "A home page for bulbs by post");
        assert_eq!(
            left_words().as_deref(),
            Some("A home page for bulbs by post, with one tulip")
        );
        // Stopped, the board is empty again, and begins anew.
        a_moment(cx);
        trek.press(cx, "x");
        trek.render(cx);
        trek.render(cx);
        assert!(trek.visible(cx, "designs-empty"));
        trek.type_text(cx, "Tea");
        assert_eq!(
            written(&trek, cx),
            ("Tea".into(), true),
            "as on a new board"
        );
        trek.press(cx, "secondary-a");
        trek.press(cx, "backspace");
        trek.click(cx, "designs-start-three");
        saved(&trek, cx, |b| b.frames.len() == 1);
    });
}

#[test]
fn a_board_with_a_name_keeps_it() {
    run(async |cx| {
        a_board_with(|kept| kept.board.frames.clear());
        let trek = show(cx);
        trek.render(cx);
        trek.click(cx, "designs-start-phone");
        let board = saved(&trek, cx, |b| b.frames.len() == 1);
        assert_eq!(board.name, "Museum");
    });
}

/// What can be done about what isn't done, the main one first.
fn offers(trek: &Trek, cx: &TestAppContext) -> Vec<String> {
    let view = view(trek, cx);
    cx.read(|cx| view.read(cx).left_offers(cx))
}

#[test]
fn without_a_model_the_main_button_opens_the_choice_and_then_tries_again() {
    use trek_core::designs::chat::{Chat, Fault, Why};
    run(async |cx| {
        a_board_with(cut_off);
        let trek = open(cx);
        let dir = designs::list_in(&designs::designs_dir()).remove(0).dir;
        // The thread it was asked in ran with the agent that would be asked now.
        let worker = trek.update(cx, |ws, cx| {
            // Its models aren't listed yet.
            let mut prefs = ws.prefs_in(&Scope::Design);
            prefs.agent = trek_core::AgentId::Direct("lmstudio".into());
            prefs.model = None;
            ws.direct_models.clear();
            ws.set_prefs_in(&Scope::Design, prefs.clone(), cx);
            ws.make_thread(None, prefs, "A bakery", false, |t| t.for_board = true, cx)
                .unwrap()
        });
        let mut chat = Chat::open(&dir);
        chat.notes[0].worker = Some(worker);
        let left = chat.notes[0].left.as_mut().unwrap();
        left.wrong = Some(Why::said(Fault::NoModel, "Pick a model first"));
        chat.notes[0].ended = Some((trek_core::designs::chat::How::Failed, "i".into()));
        chat.save(&dir).unwrap();
        trek.update(cx, |ws, cx| ws.navigate(Route::Designs, cx));
        trek.render(cx);
        assert_eq!(offers(&trek, cx), ["Pick a model", "Remove page"]);
        trek.click(cx, "designs-model");
        trek.render(cx);
        assert!(trek.visible(cx, "model-menu-body"), "the choice is open");
        trek.press(cx, "escape");
        // What's written meanwhile waits in the box.
        trek.render(cx);
        trek.type_text(cx, "With a map");
        trek.press(cx, "enter");
        trek.render(cx);
        assert_eq!(written(&trek, cx).0, "With a map");
        trek.update(cx, |ws, cx| {
            let mut prefs = ws.prefs_in(&Scope::Design);
            prefs.model = Some("one-more".into());
            ws.set_prefs_in(&Scope::Design, prefs, cx)
        });
        trek.render(cx);
        assert_eq!(offers(&trek, cx), ["Try again", "Remove page"]);
        // So it is once they're listed, as the box has the first of them then.
        trek.update(cx, |ws, cx| {
            let mut prefs = ws.prefs_in(&Scope::Design);
            prefs.model = None;
            ws.set_prefs_in(&Scope::Design, prefs, cx)
        });
        trek.render(cx);
        assert_eq!(offers(&trek, cx), ["Pick a model", "Remove page"]);
        trek.update(cx, |ws, cx| {
            let one = trek_core::catalog::ModelInfo::new("one", "One", 0, &[]);
            ws.direct_models.insert("lmstudio".into(), vec![one]);
            cx.notify();
        });
        trek.render(cx);
        assert_eq!(offers(&trek, cx), ["Try again", "Remove page"]);
    });
}

/// The board on disk now, as it is.
fn on_disk() -> Board {
    designs::list_in(&designs::designs_dir()).remove(0).board
}

#[test]
fn a_page_that_isnt_there_is_asked_for_in_words() {
    run(async |cx| {
        a_board_with(with_pages);
        let trek = show(cx);
        // N, and its first row: nothing is picked any more, and the box has the keyboard.
        trek.press(cx, "n");
        trek.press(cx, "enter");
        trek.render(cx);
        assert_eq!(at(&trek, cx), "");
        trek.type_text(cx, "The museum's shop");
        assert_eq!(written(&trek, cx), ("The museum's shop".into(), true));
        trek.press(cx, "enter");
        // Its place is there at once, and stopped it goes again.
        assert_eq!(at(&trek, cx), "New page");
        let board = saved(&trek, cx, |b| b.frames.len() == 5);
        assert!(!board.frames[4].page);
        assert_eq!(written(&trek, cx).0, "");
        // Who works for a board is listed with the other threads only when it waits for an answer.
        trek.update(cx, |ws, _| {
            use trek_core::{RunState, store::now_ms};
            let was = ws.threads[0].clone();
            let waited = ws.needs_you_count();
            let t = &mut ws.threads[0];
            (t.editor_chat, t.for_board, t.run_state) = (false, true, RunState::Idle);
            assert!(t.section(now_ms()).is_none());
            t.run_state = RunState::NeedsYou;
            assert!(t.section(now_ms()).is_some());
            assert_eq!(ws.needs_you_count(), waited + 1);
            ws.threads[0] = was;
        });
        // Whoever types on as it's sent doesn't mean the board's keys.
        for key in ["x", "backspace", "t", "i"] {
            trek.press(cx, key);
        }
        assert_eq!(at(&trek, cx), "New page");
        assert_eq!(at_work(&trek, cx), 1);
        a_moment(cx);
        trek.press(cx, "x");
        saved(&trek, cx, |b| b.frames.len() == 4);
        // What's written on is asked of nothing that's there.
        trek.press(cx, "secondary-z");
        trek.render(cx);
        assert_eq!(on_disk().frames.len(), 4);
    });
}

/// Pages asked for in words, on the board of `a_board_with`: `lands` draws them.
fn asked_for(trek: &Trek, cx: &mut TestAppContext) {
    trek.press(cx, "n");
    trek.press(cx, "enter");
    trek.type_text(cx, "The museum's shop");
    trek.press(cx, "enter");
    trek.render(cx);
    // An arrow, or Return, is the board's at once: only what may be typed on waits.
    trek.press(cx, "right");
}

fn lands(trek: &Trek, n: usize, cx: &mut TestAppContext) {
    let all = ["Shop", "Basket", "Pay"];
    view(trek, cx).update(cx, |v, cx| v.lands(n, &all, cx));
    trek.render(cx);
}

fn names(board: &Board) -> Vec<&str> {
    board.frames.iter().map(|f| f.name.as_str()).collect()
}

/// Of three pages the first was put away while the others were drawn: they come all the same,
/// and the request goes on.
#[test]
fn a_page_put_away_takes_none_of_the_others_with_it() {
    run(async |cx| {
        a_board_with(with_pages);
        let trek = show(cx);
        asked_for(&trek, cx);
        lands(&trek, 0, cx);
        assert_eq!(at(&trek, cx), "Shop");
        trek.press(cx, "backspace");
        // The next one's place stands for the request.
        let board = saved(&trek, cx, |b| names(b).contains(&"Basket"));
        assert_eq!(names(&board).len(), 5, "{:?}", names(&board));
        assert_eq!(at_work(&trek, cx), 1);
        lands(&trek, 1, cx);
        let board = saved(&trek, cx, |b| b.frame("drawn1").is_some());
        assert_eq!(names(&board)[4..], ["Basket"]);
        lands(&trek, 2, cx);
        let board = saved(&trek, cx, |b| b.frame("drawn2").is_some());
        assert_eq!(names(&board)[4..], ["Basket", "Pay"]);
        assert_eq!(board.archived.len(), 1);
        // A place that nothing came to goes with the request.
        view(&trek, cx).update(cx, |v, cx| v.is_done(cx));
        assert_eq!(at_work(&trek, cx), 0);
    });
}

/// The second was put away as the third came, though the first is there.
#[test]
fn the_last_page_has_its_place_when_the_one_before_was_put_away() {
    run(async |cx| {
        a_board_with(with_pages);
        let trek = show(cx);
        asked_for(&trek, cx);
        lands(&trek, 0, cx);
        lands(&trek, 1, cx);
        trek.press(cx, "right");
        assert_eq!(at(&trek, cx), "Basket");
        trek.press(cx, "backspace");
        lands(&trek, 2, cx);
        let board = saved(&trek, cx, |b| b.frame("drawn2").is_some());
        assert_eq!(names(&board)[4..], ["Shop", "Pay"]);
    });
}

/// A place put away before anything came to it isn't kept with what was put away.
#[test]
fn a_place_thats_put_away_leaves_nothing() {
    run(async |cx| {
        a_board_with(with_pages);
        let trek = show(cx);
        asked_for(&trek, cx);
        saved(&trek, cx, |b| b.frames.len() == 5);
        trek.press(cx, "backspace");
        let board = saved(&trek, cx, |b| b.frames.len() == 4);
        assert_eq!(board.archived.len(), 0);
    });
}

/// Another board is open when it ends: what's said has the page's own name, and one that couldn't
/// be saved there is no page.
#[test]
fn what_ends_on_another_board_is_said_by_name() {
    run(async |cx| {
        a_board_with(with_pages);
        let trek = show(cx);
        asked_for(&trek, cx);
        lands(&trek, 0, cx);
        saved(&trek, cx, |b| b.frame("drawn0").is_some());
        let dir = designs::list_in(&designs::designs_dir()).remove(0).dir;
        view(&trek, cx).update(cx, |v, cx| v.another_board(cx));
        trek.render(cx);
        lands(&trek, 1, cx);
        assert!(designs::open(&dir).unwrap().board.frame("drawn1").is_some());
        // The board can't be written any more.
        std::fs::remove_file(dir.join("board.json")).unwrap();
        lands(&trek, 2, cx);
        view(&trek, cx).update(cx, |v, cx| v.is_done(cx));
        let board = view(&trek, cx);
        let words = cx.read(|cx| board.read(cx).last_said());
        assert!(words.contains("couldn’t be saved"), "{words}");
    });
}

#[test]
fn what_trek_was_closed_on_is_off_the_board_and_said() {
    run(async |cx| {
        use trek_core::designs::chat::{Chat, How, Note, What};
        a_board_with(|kept| {
            let f = Frame::new("waits-1".into(), "New page", Kind::Web, (1440., 900.));
            kept.board.frames.push(f);
            // A copy nothing was made of: the same page twice.
            designs::copy_files(&kept.dir, "f0", "copy").unwrap();
            let mut copy = kept.board.frames[0].clone();
            (copy.id, copy.name) = ("copy".into(), "Home, improved".into());
            copy.y = 5000.;
            kept.board.frames.push(copy);
            let note = |id: &str, what, frame: &str| Note {
                id: id.into(),
                what,
                frames: vec![frame.into()],
                name: "Home".into(),
                asked: vec![],
                worker: None,
                ended: None,
                took: None,
                left: None,
            };
            let notes = vec![
                note("a", What::New, "waits-1"),
                note("b", What::Improve, "copy"),
            ];
            let chat = Chat {
                thread: None,
                notes,
            };
            chat.save(&kept.dir).unwrap();
        });
        let trek = show(cx);
        let board = saved(&trek, cx, |b| b.frames.len() == 4);
        assert!(board.frames.iter().all(|f| f.id.starts_with('f')));
        let dir = designs::list_in(&designs::designs_dir()).remove(0).dir;
        let open = Chat::open(&dir).notes;
        assert!(
            open.iter()
                .all(|n| matches!(n.ended, Some((How::Failed, _)))),
            "{open:?}"
        );
    });
}

/// The board of `a_board`, with this done to it before Trek opens.
fn a_board_with(change: impl FnOnce(&mut designs::Kept)) {
    a_board();
    let mut kept = designs::list_in(&designs::designs_dir()).remove(0);
    change(&mut kept);
    designs::save(&kept).unwrap();
}

/// The page called Home is one, with a style learned from it.
fn with_style(kept: &mut designs::Kept) {
    let page = designs::page::Files::only("<title>Home</title><h1>Home</h1>".into());
    page.keep(&kept.dir, "f0").unwrap();
    kept.board.frames[0].page = true;
    let learned = include_str!("../../trek-core/src/designs/learned.json");
    let measured = style::Measured::read(learned).unwrap();
    let learned = style::Learned::new("f0", "Home", measured);
    learned.keep(&kept.dir).unwrap();
}

/// Three takes of the phone's page, which were just made.
fn with_takes(kept: &mut designs::Kept) {
    let png = std::fs::read(designs::base(&kept.dir, "f3")).unwrap();
    let names = ["The print, whole", "The red label", "In the rain"];
    let phone = &mut kept.board.frames[3];
    (phone.page, phone.fresh) = (true, true);
    for (n, name) in names.iter().enumerate() {
        let id = format!("t{n}");
        designs::keep_pictures(&kept.dir, &id, &png, &png).unwrap();
        phone.takes.push(work::Take {
            id,
            name: name.to_string(),
            idea: "One line of it.".into(),
            w: 390.,
            h: 844.,
            set: 1,
            fresh: true,
            picture: false,
            real: false,
        });
    }
}

#[test]
fn the_takes_drawn_last_are_the_ones_looked_at() {
    run(async |cx| {
        a_board_with(|kept| {
            with_takes(kept);
            let takes = &mut kept.board.frames[3].takes;
            takes[0].set = 2;
            takes[2].set = 2;
        });
        let trek = show(cx);
        trek.press(cx, "right");
        trek.press(cx, "down");
        trek.press(cx, "enter");
        trek.render(cx);
        assert_eq!(at(&trek, cx), "The print, whole");
        // The older one is in the row above, and the new ones are side by side.
        trek.press(cx, "right");
        assert_eq!(at(&trek, cx), "In the rain");
        trek.press(cx, "left");
        trek.press(cx, "up");
        assert_eq!(at(&trek, cx), "The red label");
    });
}

#[test]
fn a_page_that_came_is_ready_until_its_gone_on_from_or_opened() {
    for key in ["right", "enter"] {
        run(async |cx| {
            a_board_with(|kept| kept.board.frames[0].fresh = true);
            let trek = show(cx);
            assert_eq!(at(&trek, cx), "Home", "it came where the keyboard is");
            let board = designs::list_in(&designs::designs_dir()).remove(0).board;
            assert!(board.frames[0].fresh);
            trek.press(cx, key);
            saved(&trek, cx, |b| !b.frames[0].fresh);
        });
    }
}

/// What a screen reader is at, by its role and name, and what the board tells it besides.
fn heard(trek: &Trek, cx: &mut TestAppContext) -> (Role, String, String) {
    let tree = trek.a11y_tree(cx);
    let at = tree.state().focus().expect("something has the focus");
    let view = view(trek, cx);
    let said = cx.read(|cx| view.read(cx).said().to_string());
    (at.role(), at.label().unwrap_or_default(), said)
}

/// The board keeps the keyboard, and the screen it's on is what a screen reader is at: it's said
/// once, and not by the board again.
#[test]
fn arriving_on_a_screen_is_said_once() {
    run(async |cx| {
        a_board();
        let trek = show(cx);
        trek.press(cx, "right");
        let (role, at, said) = heard(&trek, cx);
        assert_eq!(role, Role::ListBoxOption);
        assert!(at.starts_with("Tickets, "), "{at}");
        assert_eq!(said, "", "it's been said");
        // Where there's nothing to arrive on, that's said, and the screen isn't again.
        trek.press(cx, "right");
        trek.press(cx, "right");
        let (_, at, said) = heard(&trek, cx);
        assert!(at.starts_with("Visit, "), "{at}");
        assert!(!said.is_empty() && !said.contains("Visit"), "{said}");
        // While words are written the field has the reader, so the board tells it.
        trek.press(cx, "secondary-f");
        trek.render(cx);
        trek.type_text(cx, "home");
        let (role, _, said) = heard(&trek, cx);
        assert_ne!(role, Role::ListBoxOption);
        assert!(said.starts_with("Home, "), "{said}");
        trek.press(cx, "enter");
        let (_, at, said) = heard(&trek, cx);
        assert!(at.starts_with("Home, "), "{at}");
        assert_eq!(said, "");
    });
}

/// The board's own menus: opening one reads the row it opens on, and the arrows the next.
#[test]
fn the_boards_menus_are_read() {
    run(async |cx| {
        a_board();
        let trek = show(cx);
        for keys in [".", "n", "g"] {
            trek.press(cx, keys);
            let (role, first, _) = heard(&trek, cx);
            assert_eq!(role, Role::MenuItem, "{keys}");
            assert!(!first.is_empty(), "{keys}");
            trek.press(cx, "down");
            let (role, next, _) = heard(&trek, cx);
            assert_eq!(role, Role::MenuItem, "{keys}");
            assert!(keys == "g" || next != first, "{keys}: {next}");
            trek.press(cx, "escape");
            let (role, at, _) = heard(&trek, cx);
            assert_eq!(role, Role::ListBoxOption, "back on its screen");
            assert!(at.starts_with("Home, "), "{at}");
        }
    });
}

#[test]
fn a_screen_reader_hears_how_a_screen_stands() {
    run(async |cx| {
        a_board_with(|kept| {
            with_takes(kept);
            kept.board.frames[1].fresh = true;
        });
        let trek = show(cx);
        trek.press(cx, "right");
        let (_, words, _) = heard(&trek, cx);
        assert!(words.contains(", New, "), "{words}");
        trek.press(cx, "left");
        trek.press(cx, "right");
        let (_, words, _) = heard(&trek, cx);
        assert!(!words.contains("New"), "it was seen: {words}");
        // A version says its idea.
        trek.press(cx, "down");
        trek.press(cx, "enter");
        trek.press(cx, "right");
        let (_, words, _) = heard(&trek, cx);
        assert!(words.starts_with("The red label, "), "{words}");
        assert!(words.ends_with(". One line of it."), "{words}");
    });
}

#[test]
fn one_of_the_takes_is_kept_and_undone() {
    run(async |cx| {
        a_board_with(with_takes);
        let trek = show(cx);
        trek.press(cx, "right");
        trek.press(cx, "down");
        trek.render(cx);
        assert_eq!(at(&trek, cx), "Tickets on a phone");
        assert!(trek.visible(cx, "designs-look"), "they say they're ready");
        trek.press(cx, "enter");
        trek.render(cx);
        assert_eq!(at(&trek, cx), "The print, whole");
        assert!(trek.visible(cx, "designs-keep"));
        // Nothing here moves or archives anything of the board's.
        trek.press(cx, "backspace");
        trek.press(cx, "alt-down");
        trek.press(cx, "right");
        trek.press(cx, "right");
        assert_eq!(at(&trek, cx), "In the rain");
        trek.press(cx, "enter");
        trek.render(cx);
        assert_eq!(at(&trek, cx), "Tickets on a phone");
        let board = saved(&trek, cx, |b| b.frame("t2").is_some());
        assert_eq!(board.frames.len(), 4);
        let names: Vec<_> = (board.frame("t2").unwrap().takes.iter())
            .map(|t| t.name.as_str())
            .collect();
        assert_eq!(names, ["The print, whole", "The red label", "As it was"]);
        trek.press(cx, "secondary-z");
        saved(&trek, cx, |b| {
            b.frame("f3").is_some_and(|f| f.takes.len() == 3)
        });
    });
}

#[test]
fn takes_can_wait_and_none_is_lost() {
    run(async |cx| {
        a_board_with(with_takes);
        let trek = show(cx);
        trek.press(cx, "right");
        trek.press(cx, "down");
        trek.press(cx, "escape");
        trek.render(cx);
        assert!(!trek.visible(cx, "designs-look"));
        saved(&trek, cx, |b| !b.frame("f3").unwrap().fresh);
        // T has them again, and Esc leaves without keeping one.
        trek.press(cx, "t");
        trek.render(cx);
        assert!(trek.visible(cx, "designs-keep"));
        trek.press(cx, "escape");
        trek.render(cx);
        assert_eq!(at(&trek, cx), "Tickets on a phone");
        let kept = designs::list_in(&designs::designs_dir()).remove(0);
        assert_eq!(kept.board.frame("f3").unwrap().takes.len(), 3);
    });
}

#[test]
fn the_view_goes_back_to_a_take_when_the_rest_are_stopped() {
    run(async |cx| {
        a_board_with(with_takes);
        let trek = show(cx);
        trek.press(cx, "right");
        trek.press(cx, "down");
        trek.press(cx, "enter");
        let view = view(&trek, cx);
        cx.update(|cx| view.update(cx, |v, cx| v.five(cx)));
        trek.press(cx, "down");
        trek.render(cx);
        assert_eq!(at(&trek, cx), "A version", "its place is there at once");
        assert!(!trek.visible(cx, "designs-keep"));
        trek.press(cx, "x");
        trek.render(cx);
        assert_eq!(at(&trek, cx), "In the rain");
        assert!(cx.read(|cx| view.read(cx).picked_in_view()));
    });
}

#[test]
fn takes_that_were_seen_are_not_new_again_after_an_undo() {
    run(async |cx| {
        a_board_with(with_takes);
        let trek = show(cx);
        trek.press(cx, "alt-down");
        trek.press(cx, "right");
        trek.press(cx, "down");
        trek.render(cx);
        assert_eq!(at(&trek, cx), "Tickets on a phone");
        assert!(trek.visible(cx, "designs-look"));
        trek.press(cx, "escape");
        trek.press(cx, "secondary-z");
        trek.render(cx);
        assert_eq!(at(&trek, cx), "Home", "only what was undone is picked");
        let board = saved(&trek, cx, |b| !b.frame("f3").unwrap().fresh);
        assert!(board.frame("f3").unwrap().takes.iter().all(|t| !t.fresh));
    });
}

/// The first two are pages an agent can change.
fn with_pages(kept: &mut designs::Kept) {
    for f in &mut kept.board.frames[..2] {
        f.page = true;
    }
}

/// What's written in the board's message box, and whether it has the keyboard.
fn written(trek: &Trek, cx: &mut TestAppContext) -> (String, bool) {
    let view = view(trek, cx);
    trek.window(cx, |window, cx| {
        let composer = view.update(cx, |v, cx| v.composer(window, cx));
        let c = composer.read(cx);
        (c.text(cx), c.focus_handle(cx).is_focused(window))
    })
}

#[test]
fn whats_begun_stays_whatever_is_picked_and_letters_are_only_letters_there() {
    run(async |cx| {
        a_board_with(with_pages);
        let trek = show(cx);
        trek.render(cx);
        assert!(trek.visible(cx, "designs-message"));
        trek.press(cx, "/");
        trek.type_text(cx, "tip bigger");
        assert_eq!(written(&trek, cx), ("tip bigger".into(), true));
        assert!(!is_open(&trek, cx), "no letter was the board's");
        trek.press(cx, "escape");
        trek.press(cx, "right");
        trek.render(cx);
        assert_eq!(at(&trek, cx), "Tickets");
        assert_eq!(written(&trek, cx), ("tip bigger".into(), false));
        // A page is drawn from a picture, as it's told: what's written is what was asked.
        trek.press(cx, "down");
        trek.render(cx);
        assert_eq!(at(&trek, cx), "Tickets on a phone");
        trek.press(cx, "/");
        trek.press(cx, "enter");
        trek.render(cx);
        assert_eq!(written(&trek, cx).0, "");
        let dir = designs::list_in(&designs::designs_dir()).remove(0).dir;
        let notes = trek_core::designs::chat::Chat::open(&dir).notes;
        let asked = notes.last().and_then(|n| n.left.as_ref()).map(|l| &l.ask);
        assert!(
            matches!(asked, Some(work::Ask::Redraw { words }) if words == "tip bigger"),
            "{asked:?}"
        );
    });
}

#[test]
fn a_frame_says_what_can_be_done_with_it() {
    run(async |cx| {
        a_board_with(with_pages);
        let trek = show(cx);
        trek.render(cx);
        // Close up there's room for the words; far out the menu still has everything.
        for id in ["takes", "improve", "point", "build", "more"] {
            assert!(
                trek.visible(cx, SharedString::from(format!("designs-{id}"))),
                "{id}"
            );
        }
        trek.press(cx, "1");
        trek.render(cx);
        trek.press(cx, ".");
        trek.render(cx);
        assert!(trek.visible(cx, "designs-menu"));
        trek.press(cx, "enter");
        trek.render(cx);
        assert!(is_open(&trek, cx), "its first row opens it");
        trek.press(cx, ".");
        trek.press(cx, "enter");
        trek.render(cx);
        assert!(!is_open(&trek, cx), "and goes back");
        // Several have no label of their own to stand at.
        trek.press(cx, "shift-right");
        trek.render(cx);
        assert!(!trek.visible(cx, "designs-more"));
        assert!(trek.visible(cx, "designs-strip"));
        assert!(!trek.visible(cx, "designs-message"));
    });
}

/// What was picked for the board's own agents says nothing of what one that builds may do: that's
/// as a new thread's is just then, said in the box, and changed there.
#[test]
fn what_is_built_is_built_with_the_access_a_new_thread_has() {
    run(async |cx| {
        a_board_with(with_style);
        let trek = show(cx);
        let set = |cx: &mut TestAppContext, scope, level| {
            trek.update(cx, |ws, cx| {
                let mut prefs = ws.prefs_in(&scope);
                prefs.hand_holding = level;
                ws.set_prefs_in(&scope, prefs, cx);
            })
        };
        set(cx, Scope::Design, HandHolding::Auto);
        trek.update(cx, |ws, _| {
            ws.draft_prefs.hand_holding = HandHolding::Supervised
        });
        let level = |cx: &TestAppContext| {
            trek.read(cx, |ws, _| {
                let made = ws.threads.iter().find(|t| t.title == "Build Home");
                made.map(|t| t.hand_holding)
            })
        };
        trek.press(cx, "b");
        trek.render(cx);
        assert!(trek.visible(cx, "designs-build-access"));
        trek.press(cx, "enter");
        trek.wait(cx, "it's being built", |ws| {
            ws.threads.iter().any(|t| t.title == "Build Home")
        })
        .await;
        assert_eq!(level(cx), Some(HandHolding::Supervised));

        // Another, picked in the box, for this one alone.
        let id = trek.thread_id(cx);
        trek.update(cx, |ws, cx| {
            ws.delete_thread(&id, cx);
            ws.navigate(Route::Designs, cx)
        });
        trek.render(cx);
        trek.press(cx, "b");
        trek.render(cx);
        trek.click(cx, "designs-build-access");
        trek.press(cx, "down");
        trek.press(cx, "enter");
        trek.render(cx);
        trek.press(cx, "enter");
        trek.wait(cx, "it's being built", |ws| {
            ws.threads.iter().any(|t| t.title == "Build Home")
        })
        .await;
        assert_eq!(level(cx), Some(HandHolding::AutoAcceptEdits));
        let draft = trek.read(cx, |ws, _| ws.draft_prefs.hand_holding);
        assert_eq!(draft, HandHolding::Supervised);
    });
}

/// Held down, a key that puts away or stops does it once.
#[test]
fn a_held_key_puts_one_away() {
    run(async |cx| {
        a_board();
        let trek = show(cx);
        trek.press(cx, "backspace");
        for _ in 0..3 {
            let held = gpui_kit::KeyDownEvent {
                keystroke: gpui_kit::Keystroke::parse("backspace").unwrap(),
                is_held: true,
                prefer_character_input: false,
            };
            trek.window(cx, |window, cx| {
                window.dispatch_event(gpui_kit::PlatformInput::KeyDown(held), cx)
            });
        }
        assert_eq!(saved(&trek, cx, |b| b.frames.len() < 4).frames.len(), 3);
    });
}

#[test]
fn building_asks_where_first() {
    run(async |cx| {
        a_board_with(with_pages);
        let trek = show(cx);
        trek.render(cx);
        trek.press(cx, "b");
        trek.render(cx);
        assert!(trek.visible(cx, "designs-build-go"));
        assert!(!trek.visible(cx, "designs-message"));
        trek.press(cx, "escape");
        trek.render(cx);
        assert!(!trek.visible(cx, "designs-build-go"));
        assert_eq!(at(&trek, cx), "Home");
    });
}

#[test]
fn a_design_is_handed_to_a_thread_that_builds_it() {
    run(async |cx| {
        a_board_with(|kept| {
            with_style(kept);
            kept.board.frames[0].asked.push(designs::Asked {
                part: None,
                words: "Larger title".into(),
            });
        });
        let trek = show(cx);
        let designs = view(&trek, cx);
        let (project, prefs) = (trek.project.clone(), trek.read(cx, |ws, _| ws.prefs()));
        cx.update(|cx| {
            designs.update(cx, |view, cx| {
                view.build(project.clone(), prefs, "Only the top".into(), cx)
            })
        });
        let there = |ws: &trek_app::workspace::Workspace| {
            let made = |t: &&trek_core::store::Thread| t.title == "Build Home";
            ws.threads.iter().find(made).map(|t| t.id.clone())
        };
        trek.wait(
            cx,
            "the thread is made and gone to",
            move |ws| matches!((&ws.route, there(ws)), (Route::Thread(at), Some(id)) if *at == id),
        )
        .await;
        let id = trek.thread_id(cx);
        let said = trek.items(cx, &id).into_iter().find_map(|i| match i {
            trek_core::store::Item::User { text, images, .. } => Some((text, images)),
            _ => None,
        });
        let (words, pictures) = said.expect("a first message");
        let folder = designs::hand::folder(&id).unwrap();
        assert!(words.contains(&folder.display().to_string()), "{words}");
        assert!(words.contains("- Larger title\n") && words.contains("Only the top"));
        assert_eq!(pictures, [folder.join("home.png").display().to_string()]);
        for file in ["home/page.html", "style.md"] {
            assert!(folder.join(file).is_file(), "{file}");
        }
        // What it was given is its own: it goes when the thread does.
        trek.update(cx, |ws, cx| ws.delete_thread(&id, cx));
        assert!(!folder.exists());
        saved(&trek, cx, |b| b.frames.len() == 4);
    });
}

/// Whether the message box is at the board's foot, and whether it's in the panel beside it.
fn boxes(trek: &Trek, cx: &mut TestAppContext) -> (bool, bool) {
    trek.render(cx);
    let slim = trek.visible(cx, "designs-message");
    (slim, trek.visible(cx, "design-chat-about"))
}

#[test]
fn the_chat_beside_the_board_has_the_box_and_all_thats_in_it() {
    run(async |cx| {
        a_board_with(with_pages);
        let trek = show(cx);
        assert_eq!(boxes(&trek, cx), (true, false), "closed until asked for");
        trek.press(cx, "/");
        trek.type_text(cx, "tip bigger");
        trek.press(cx, "secondary-j");
        assert_eq!(boxes(&trek, cx), (false, true), "one place to write");
        assert_eq!(written(&trek, cx), ("tip bigger".into(), true));
        trek.type_text(cx, ", please");
        trek.press(cx, "secondary-j");
        assert_eq!(boxes(&trek, cx), (true, false));
        assert_eq!(written(&trek, cx), ("tip bigger, please".into(), true));
        // Another tool in front, and the box is the board's again.
        trek.press(cx, "secondary-j");
        trek.update(cx, |_, cx| {
            let git = trek_app::workspace::PanelTool::Git;
            cx.emit(trek_app::workspace::WorkspaceEvent::OpenTool(git))
        });
        assert_eq!(boxes(&trek, cx), (true, false));
        // Elsewhere the panel is as it was left there, and it has no such tool.
        let open = |cx: &TestAppContext| cx.read(|cx| trek.root.read(cx).right_panel.read(cx).open);
        assert!(open(cx));
        trek.update(cx, |ws, cx| ws.navigate(Route::Draft { project: None }, cx));
        trek.render(cx);
        assert!(!open(cx));
        trek.update(cx, |ws, cx| ws.navigate(Route::Designs, cx));
        assert_eq!(boxes(&trek, cx), (true, false));
        assert!(open(cx), "and here it's as it was left here");
    });
}

#[test]
fn whats_asked_is_said_in_the_boards_own_thread() {
    run(async |cx| {
        a_board_with(with_pages);
        let trek = show(cx);
        trek.press(cx, "/");
        trek.type_text(cx, "Larger times");
        trek.press(cx, "enter");
        trek.render(cx);
        trek.press(cx, "secondary-j");
        trek.render(cx);
        let id = trek
            .read(cx, |ws, _| ws.design.thread.clone())
            .expect("the board has a thread now");
        let first = trek.items(cx, &id).into_iter().next();
        use trek_core::store::Item;
        assert!(
            matches!(&first, Some(Item::User { text, aside: true, .. }) if text == "Larger times"),
            "{first:?}"
        );
        let hidden = |ws: &trek_app::workspace::Workspace| ws.thread(&id).unwrap().editor_chat;
        assert!(trek.read(cx, |ws, _| hidden(ws)), "it's in no list");
        // Stopped, or no page to work on: either way it's said, once.
        trek.press(cx, "escape");
        trek.press(cx, "x");
        let id = id.clone();
        trek.wait(cx, "how it ended is said", {
            let id = id.clone();
            move |ws| {
                let ends = |i: &&Item| matches!(i, Item::TurnEnd { .. });
                (ws.live.get(&id)).is_some_and(|l| l.items.iter().filter(ends).count() == 1)
            }
        })
        .await;
        assert!(matches!(trek.items(cx, &id)[1], Item::Notice { .. }));
        trek.render(cx);
        assert!(!trek.visible(cx, ("design-chat-line", 0usize)));
    });
}

#[test]
fn whats_written_beside_a_board_goes_to_the_board() {
    run(async |cx| {
        use trek_core::store::Item;
        a_board_with(with_pages);
        let trek = show(cx);
        trek.press(cx, "secondary-j");
        trek.press(cx, "/");
        trek.type_text(cx, "Larger times");
        trek.press(cx, "enter");
        trek.render(cx);
        assert_eq!(
            written(&trek, cx),
            (String::new(), true),
            "one goes on writing there"
        );
        let board = trek.read(cx, |ws, _| ws.design.thread.clone()).unwrap();
        assert!(
            trek.read(cx, |ws, _| ws.last_prompt_thread(None).is_err()),
            "the key back to the last prompt leads to no board"
        );
        // A request's own thread is shown and at work: the other key to send with says it to the
        // board too, not to whoever is there.
        let other = trek.update(cx, |ws, cx| {
            let dir = designs::list_in(&designs::designs_dir()).remove(0).dir;
            let id = ws.board_thread("Another", &dir, cx).unwrap();
            ws.show_design_thread(Some(id.clone()), cx);
            ws.live.entry(id.clone()).or_default().turn_started = Some(std::time::Instant::now());
            assert!(ws.turn_running_in(&Scope::Design));
            let how = Some(trek_core::settings::FollowUp::Steer);
            ws.send_typed(&Scope::Design, "And a date".into(), vec![], how, cx);
            id
        });
        trek.render(cx);
        let said = |id: &str, cx: &TestAppContext| {
            let mut items = trek.items(cx, id).into_iter();
            items.any(|i| matches!(i, Item::User { text, .. } if text == "And a date"))
        };
        assert!(!said(&other, cx));
        let kept = said(&board, cx) || written(&trek, cx).0 == "And a date";
        assert!(kept, "it's asked of the board, or still in the box");
    });
}

#[test]
fn words_for_a_part_that_isnt_there_yet_stay_in_the_box() {
    run(async |cx| {
        a_board_with(with_pages);
        let trek = show(cx);
        trek.render(cx);
        let view = view(&trek, cx);
        // Sent in the moment the page is still being read.
        trek.window(cx, |_, cx| {
            view.update(cx, |v, cx| v.point(cx));
            trek.ws.update(cx, |ws, cx| {
                let words = "One size smaller".into();
                ws.send_typed(&Scope::Design, words, vec![], None, cx)
            });
        });
        trek.render(cx);
        assert_eq!(written(&trek, cx).0, "One size smaller");
    });
}

/// A thread for the board in which its versions, drawn, were said to be.
fn a_chat(trek: &Trek, cx: &mut TestAppContext) -> String {
    use trek_core::designs::chat::{Chat, How, Note, What};
    use trek_core::store::Item;
    let dir = designs::list_in(&designs::designs_dir()).remove(0).dir;
    let (thread, ids) = trek.update(cx, |ws, cx| {
        let thread = ws.board_thread("Museum", &dir, cx).unwrap();
        let said = vec![
            Item::User {
                text: "Five versions of Tickets on a phone".into(),
                images: vec![],
                at: Some(1),
                resume: None,
                aside: true,
            },
            Item::Assistant {
                text: "Three ways to say it.".into(),
            },
            Item::TurnEnd {
                at: 2,
                took_secs: 1,
            },
        ];
        let ids = ws.write_in(&thread, said, cx);
        (thread, ids)
    });
    let chat = Chat {
        thread: Some(thread),
        notes: vec![Note {
            id: "n".into(),
            what: What::Versions(1),
            frames: vec!["f3".into()],
            name: "Tickets on a phone".into(),
            asked: vec![ids[0].clone()],
            worker: None,
            ended: Some((How::Made, ids[2].clone())),
            took: None,
            left: None,
        }],
    };
    chat.save(&dir).unwrap();
    ids[2].clone()
}

#[test]
fn versions_are_looked_at_from_the_chat_and_it_says_which_was_kept() {
    run(async |cx| {
        a_board_with(with_takes);
        let trek = open(cx);
        let end = a_chat(&trek, cx);
        trek.update(cx, |ws, cx| ws.navigate(Route::Designs, cx));
        trek.render(cx);
        trek.press(cx, "secondary-j");
        trek.render(cx);
        let look = SharedString::from(format!("design-look-{end}"));
        assert!(trek.visible(cx, look.clone()), "they're ready");
        trek.click(cx, SharedString::from(format!("design-version-{end}-t2")));
        trek.render(cx);
        assert_eq!(at(&trek, cx), "In the rain", "that one, among the others");
        assert!(trek.visible(cx, "designs-keep"));
        assert!(!trek.visible(cx, look.clone()), "it says what's picked");
        trek.press(cx, "enter");
        trek.render(cx);
        saved(&trek, cx, |b| b.frame("t2").is_some());
        assert!(!trek.visible(cx, SharedString::from(format!("design-version-{end}-t2"))));
        // Undone, there's a choice to make again.
        trek.press(cx, "secondary-z");
        trek.render(cx);
        assert!(trek.visible(cx, look));
    });
}

/// A page was asked for, and Trek was closed before any of it was drawn.
fn cut_off(kept: &mut designs::Kept) {
    use trek_core::designs::chat::{Chat, Left, Note, What};
    let place = Frame::new("waits-1".into(), "New page", Kind::Web, (1440., 900.));
    kept.board.frames = vec![place];
    let ask = work::Ask::New {
        words: "A bakery’s home page".into(),
        style: false,
    };
    let note = Note {
        id: "a".into(),
        what: What::New,
        frames: vec!["waits-1".into()],
        name: "New page".into(),
        asked: vec![],
        worker: None,
        ended: None,
        took: None,
        left: Some(Left {
            ask,
            on: vec![],
            with: vec![],
            set: 1,
            here: Default::default(),
            came: false,
            unseen: false,
            plan: String::new(),
            wrong: None,
        }),
    };
    let chat = Chat {
        thread: None,
        notes: vec![note],
    };
    chat.save(&kept.dir).unwrap();
}

/// The words of the request that isn't done, if there's one.
fn left_words() -> Option<String> {
    let dir = designs::list_in(&designs::designs_dir()).remove(0).dir;
    let left = trek_core::designs::chat::Chat::open(&dir)
        .notes
        .pop()?
        .left?;
    match left.ask {
        work::Ask::New { words, .. } => Some(words),
        _ => None,
    }
}

#[test]
fn a_request_trek_was_closed_on_is_there_to_go_on_with() {
    run(async |cx| {
        a_board_with(cut_off);
        let trek = show(cx);
        trek.render(cx);
        assert_eq!(at(&trek, cx), "New page", "its place is kept");
        assert!(trek.visible(cx, "designs-again"));
        assert_eq!(left_words().as_deref(), Some("A bakery’s home page"));
        // It's begun again, and nothing more is offered for it meanwhile.
        trek.press(cx, "enter");
        trek.render(cx);
        assert!(!trek.visible(cx, "designs-again"));
        assert_eq!(left_words().as_deref(), Some("A bakery’s home page"));
        let dir = designs::list_in(&designs::designs_dir()).remove(0).dir;
        assert_eq!(
            trek_core::designs::chat::Chat::open(&dir).notes.len(),
            1,
            "it's the same request"
        );
        // Stopped by the person, it's over.
        trek.press(cx, "x");
        trek.render(cx);
        assert_eq!(left_words(), None);
        saved(&trek, cx, |b| b.frames.is_empty());
    });
}

/// The connection was gone, or the plan's limit was reached, before the agent had said a word: its
/// thread goes on by itself once that's over, and what it makes is still for this page.
#[test]
fn a_request_whose_thread_waits_is_followed_after_a_restart() {
    use trek_core::{designs::chat::Chat, limit, store::Store};
    run(async |cx| {
        a_board_with(cut_off);
        let of = common::new_project("work");
        let store = Store::in_memory().unwrap();
        let (agent, hands) = (common::mock(), HandHolding::Supervised);
        let thread = store
            .create_thread(Some(&of), agent, None, Effort::default(), hands)
            .unwrap();
        let now = trek_core::store::now_ms();
        let hour = Some(now + 60 * 60 * 1000);
        let scope = limit::LimitScope::Session;
        let pause = limit::Pause::new("You’ve hit your limit".into(), hour, scope, now, true);
        store
            .update_thread(&thread.id, |t| {
                (t.paused, t.for_board) = (Some(pause), true);
            })
            .unwrap();
        let dir = designs::list_in(&designs::designs_dir()).remove(0).dir;
        let mut chat = Chat::open(&dir);
        chat.notes[0].worker = Some(thread.id.clone());
        chat.save(&dir).unwrap();

        let (ws, root, window) = common::launch(cx, store, common::settings());
        let trek = Trek {
            ws,
            root,
            window,
            project: of,
        };
        trek.update(cx, |ws, cx| ws.navigate(Route::Designs, cx));
        trek.render(cx);
        assert!(!trek.visible(cx, "designs-again"), "it's being done");
        assert_eq!(Chat::open(&dir).notes[0].ended, None);
    });
}

/// The window was closed while it was drawn, and the agent was done before another was opened:
/// what it made is there to be taken in, and nobody is told that Trek was closed.
#[test]
fn whats_made_while_no_window_is_open_is_taken_in() {
    use trek_core::{designs::chat::Chat, store::Item, store::Store};
    run(async |cx| {
        a_board_with(cut_off);
        let of = common::new_project("work");
        let store = Store::in_memory().unwrap();
        let (agent, hands) = (common::mock(), HandHolding::Supervised);
        let thread = store
            .create_thread(Some(&of), agent, None, Effort::default(), hands)
            .unwrap();
        let made = [
            ("pages.json", r#"[{"name": "Home", "file": "page-1.html"}]"#),
            ("page-1.html", "<h1>Bread</h1>"),
        ];
        for (file, words) in made {
            std::fs::write(of.join(file), words).unwrap();
        }
        store
            .update_thread(&thread.id, |t| {
                (t.for_board, t.cwd) = (true, Some(of.clone()));
            })
            .unwrap();
        let text = "Here it is.".into();
        store
            .append_items(&thread.id, [("a1", &Item::Assistant { text })])
            .unwrap();
        let dir = designs::list_in(&designs::designs_dir()).remove(0).dir;
        let mut chat = Chat::open(&dir);
        chat.notes[0].worker = Some(thread.id.clone());
        chat.save(&dir).unwrap();

        let (ws, root, window) = common::launch(cx, store, common::settings());
        let trek = Trek {
            ws,
            root,
            window,
            project: of,
        };
        trek.update(cx, |ws, cx| ws.navigate(Route::Designs, cx));
        trek.render(cx);
        assert_eq!(at_work(&trek, cx), 1);
        assert!(!trek.visible(cx, "designs-again"));
        assert_eq!(Chat::open(&dir).notes[0].ended, None);
    });
}

/// A page whose process ended says why where it was running, with what does something about it.
#[test]
fn a_page_that_stops_says_why_and_is_run_again() {
    run(async |cx| {
        a_board_with(with_pages);
        let trek = show(cx);
        trek.press(cx, "enter");
        trek.render(cx);
        assert!(is_open(&trek, cx));
        let why = "This page was stopped: it used more than 1 GB of memory.";
        view(&trek, cx).update(cx, |v, cx| v.page_ended("f0".into(), why.into(), cx));
        trek.render(cx);
        assert_eq!(offers(&trek, cx), ["Run it again", "Back to the board"]);
        trek.press(cx, "enter");
        trek.render(cx);
        assert_eq!(offers(&trek, cx), Vec::<&str>::new());
        assert!(is_open(&trek, cx), "it runs where it was");
        // Gone back from, nothing is left of it.
        view(&trek, cx).update(cx, |v, cx| v.page_ended("f0".into(), why.into(), cx));
        trek.press(cx, "escape");
        trek.render(cx);
        assert_eq!(offers(&trek, cx), Vec::<&str>::new());
    });
}

#[test]
fn what_isnt_done_is_said_in_sight_on_a_page_longer_than_the_pane() {
    run(async |cx| {
        a_board_with(|kept| {
            cut_off(kept);
            kept.board.frames[0].h = 9000.;
        });
        let trek = show(cx);
        // As wide as it is on its own: its foot is far below the window.
        trek.press(cx, "0");
        trek.render(cx);
        trek.render(cx);
        let (way, sheet) = (
            trek.bounds(cx, "designs-again").unwrap(),
            trek.bounds(cx, "designs-message").unwrap(),
        );
        assert!(way.bottom() <= sheet.top(), "{way:?} over {sheet:?}");
    });
}

#[test]
fn a_request_that_isnt_done_can_be_let_go() {
    run(async |cx| {
        a_board_with(cut_off);
        let trek = show(cx);
        trek.press(cx, "x");
        trek.render(cx);
        assert_eq!(left_words(), None);
        saved(&trek, cx, |b| b.frames.is_empty());
    });
}

/// The request of `cut_off`, which isn't done for `fault`, with `said` about it.
fn left_for(fault: trek_core::designs::chat::Fault, said: &str) -> impl Fn(&mut designs::Kept) {
    use trek_core::designs::chat::{Chat, How, Why};
    let said = said.to_string();
    move |kept| {
        cut_off(kept);
        let mut chat = Chat::open(&kept.dir);
        let how = match fault.waits() {
            true => How::Made,
            false => How::Failed,
        };
        chat.notes[0].ended = Some((how, "end".into()));
        chat.notes[0].left.as_mut().unwrap().wrong = Some(Why::said(fault, said.clone()));
        chat.save(&kept.dir).unwrap();
    }
}

/// The first of several pages is there: the others wait for a yes, and Return only opens it.
#[test]
fn the_first_of_several_pages_waits_for_a_yes() {
    use trek_core::designs::chat::{Chat, Fault};
    let first = |kept: &mut designs::Kept| {
        left_for(Fault::First, "Pricing, Docs")(kept);
        let mut page = Frame::new("home".into(), "Home", Kind::Web, (1440., 900.));
        (page.page, page.fresh) = (true, true);
        let png = a_png(1440, 900);
        designs::keep_pictures(&kept.dir, "home", &png, &png).unwrap();
        // It stands after the page as it is now, and is what one comes back for.
        let was = Frame::new("was".into(), "As it is", Kind::Web, (1440., 900.));
        page.x = 1600.;
        designs::keep_pictures(&kept.dir, "was", &png, &png).unwrap();
        kept.board.frames = vec![was, page];
        let mut chat = Chat::open(&kept.dir);
        chat.notes[0].frames.push("home".into());
        let left = chat.notes[0].left.as_mut().unwrap();
        (left.came, left.here[0]) = (true, Some("home".into()));
        chat.save(&kept.dir).unwrap();
    };
    run(async |cx| {
        a_board_with(first);
        let trek = show(cx);
        trek.render(cx);
        assert_eq!(offers(&trek, cx), ["Go on with the rest", "That’s all"]);
        let words = heard(&trek, cx);
        assert!(words.1.contains("the first of 3 pages"), "{words:?}");
        // What's said meanwhile stands clear of the two.
        let rest = trek.bounds(cx, "designs-rest").expect("it's drawn");
        let view = view(&trek, cx);
        let (foot, middle) = trek.window(cx, |window, cx| {
            let (over, middle) = view.read(cx).toasts_over(window, cx);
            (window.viewport_size().height - over, middle)
        });
        assert!(foot <= rest.top(), "{foot:?} is over {rest:?}");
        let under = trek.bounds(cx, "designs-under").expect("it's drawn");
        let off = (middle - under.center().x).abs();
        assert!(off < px(1.), "{middle:?} isn't the middle of {under:?}");
        trek.press(cx, "enter");
        trek.render(cx);
        assert!(is_open(&trek, cx), "it's looked at first");
        assert_eq!(left_words().as_deref(), Some("A bakery’s home page"));
        trek.press(cx, "escape");
        // A yes: they're asked for, and it stays.
        trek.press(cx, "y");
        trek.render(cx);
        assert_eq!(offers(&trek, cx), Vec::<&str>::new());
        let board = saved(&trek, cx, |b| b.frames.len() == 3);
        assert!(board.frame("home").is_some());
    });
    run(async |cx| {
        a_board_with(first);
        let trek = show(cx);
        trek.press(cx, "x");
        trek.render(cx);
        assert_eq!(left_words(), None);
        assert_eq!(names(&on_disk()), ["As it is", "Home"], "what's made stays");
    });
    // Whoever drew it can't go on (its thread is gone): what's said still changes the first, and
    // isn't a yes to the others.
    run(async |cx| {
        a_board_with(first);
        let trek = show(cx);
        trek.press(cx, "/");
        trek.type_text(cx, "a smaller header");
        trek.press(cx, "enter");
        trek.render(cx);
        assert_eq!(on_disk().frames.len(), 2, "no place for another page");
        let dir = designs::list_in(&designs::designs_dir()).remove(0).dir;
        let notes = Chat::open(&dir).notes;
        let still = |n: &trek_core::designs::chat::Note| {
            let wrong = n.left.as_ref().and_then(|l| l.wrong.as_ref());
            wrong.is_some_and(|w| w.fault == Fault::First)
        };
        assert!(still(&notes[0]), "the others still wait");
        assert_eq!(notes.len(), 2);
        assert_eq!(notes[1].what, trek_core::designs::chat::What::Change);
        assert_eq!(notes[1].frames, ["home"]);
    });
}

/// Nothing real could be seen: it's said before anything is drawn, with a way to bring it in.
#[test]
fn whats_not_seen_is_said_and_a_page_can_be_added() {
    use trek_core::designs::chat::Fault;
    run(async |cx| {
        a_board_with(left_for(Fault::WhichOne, ""));
        let trek = show(cx);
        trek.render(cx);
        assert_eq!(
            offers(&trek, cx),
            ["Add a page or pictures", "Draw it without", "Remove page"]
        );
        trek.press(cx, "n");
        trek.render(cx);
        assert!(trek.visible(cx, "designs-menu"));
    });
}

/// Nobody can know which site "my website" is: Trek asks, and what's typed next is the answer.
#[test]
fn asked_which_site_its_answer_is_typed_at_once() {
    run(async |cx| {
        let trek = show(cx);
        trek.render(cx);
        trek.type_text(cx, "redesign my website");
        trek.press(cx, "enter");
        trek.render(cx);
        a_moment(cx);
        trek.render(cx);
        trek.render(cx);
        assert_eq!(
            offers(&trek, cx),
            ["Add a page or pictures", "Draw it without", "Remove page"]
        );
        trek.type_text(cx, "lamps.example");
        assert_eq!(written(&trek, cx), ("lamps.example".into(), true));
    });
}

/// A picture of a page has no parts, but it's improved: the copy is drawn from what it shows.
#[test]
fn a_picture_is_improved_beside_itself() {
    use trek_core::designs::chat::Chat;
    run(async |cx| {
        a_board();
        let trek = show(cx);
        assert_eq!(at(&trek, cx), "Home");
        trek.press(cx, "i");
        trek.render(cx);
        saved(&trek, cx, |b| {
            b.frames.iter().any(|f| f.name == "Home, improved")
        });
        let dir = designs::list_in(&designs::designs_dir()).remove(0).dir;
        let left = Chat::open(&dir).notes.pop().and_then(|n| n.left).unwrap();
        assert!(
            matches!(left.ask, work::Ask::Redraw { .. }),
            "{:?}",
            left.ask
        );
    });
}

/// The picture a page was before one was drawn from it is a version too: words about it draw a page
/// from that picture, in its place, and don't look for one that isn't there.
#[test]
fn words_about_a_version_that_is_a_picture_draw_it() {
    use trek_core::designs::chat::Chat;
    run(async |cx| {
        a_board_with(|kept| {
            with_takes(kept);
            kept.board.frames[3].takes[0].picture = true;
        });
        let trek = show(cx);
        for key in ["right", "down", "enter"] {
            trek.press(cx, key);
        }
        trek.render(cx);
        assert_eq!(at(&trek, cx), "The print, whole");
        trek.press(cx, "/");
        trek.type_text(cx, "tip calmer");
        trek.press(cx, "enter");
        trek.render(cx);
        let dir = designs::list_in(&designs::designs_dir()).remove(0).dir;
        let note = Chat::open(&dir).notes.pop().unwrap();
        assert_eq!(note.frames, ["t0"], "in its own place");
        let ask = note.left.unwrap().ask;
        assert!(
            matches!(&ask, work::Ask::Redraw { words } if words == "tip calmer"),
            "{ask:?}"
        );
    });
}

/// What a phone is answered.
fn phone<T>(
    trek: &Trek,
    cx: &mut TestAppContext,
    make: impl FnOnce(tr::Reply<T>) -> tr::HostRequest,
) -> tr::HostResult<T> {
    let (reply, mut rx) = tokio::sync::oneshot::channel();
    trek.update(cx, |ws, cx| ws.remote_request(make(reply), cx));
    cx.run_until_parked();
    rx.try_recv().expect("answered")
}

#[test]
fn a_phone_is_shown_the_boards_as_pictures_and_nothing_more() {
    run(async |cx| {
        a_board();
        let mut kept = designs::list_in(&designs::designs_dir()).remove(0);
        kept.board.frames[1].from = Some("https://me:pass@example.com/secret?token=1".into());
        (kept.board.frames[1].page, kept.board.frames[2].fresh) = (true, true);
        std::fs::write(kept.dir.join("frames/f1/page.html"), "<b>the page</b>").unwrap();
        designs::save(&kept).unwrap();
        let trek = show(cx);
        trek.press(cx, "right");
        let boards = phone(&trek, cx, |reply| tr::HostRequest::Designs { reply }).unwrap();
        let [row] = &boards.boards[..] else {
            panic!("{boards:?}")
        };
        assert_eq!((row.name.as_str(), row.screens), ("Museum", 4));
        assert_eq!(row.cover.as_ref().unwrap().picture, "f0");
        assert_eq!(row.state, Some(tr::DesignState::Ready));
        assert!(row.changed_at > 0);
        let board_id = row.board_id.clone();
        let one = |rev: Option<String>| {
            let board_id = board_id.clone();
            move |reply| tr::HostRequest::Design {
                req: tr::DesignRequest { board_id, rev },
                reply,
            }
        };
        let board = phone(&trek, cx, one(None)).unwrap();
        let names: Vec<_> = board.screens.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["Home", "Tickets", "Visit", "Tickets on a phone"]);
        assert_eq!(board.screens[1].site.as_deref(), Some("example.com"));
        // No page, no address and no file's place is in any of it.
        let all = serde_json::to_string(&(&boards, &board)).unwrap();
        let data = trek_core::paths::data_dir();
        for never in ["the page", "secret", "pass", "://", ".png", ".html"] {
            assert!(!all.contains(never), "{never} in {all}");
        }
        assert!(!all.contains(&*data.to_string_lossy()));
        // Asked again, it's the same until something changes.
        let again = phone(&trek, cx, one(Some(board.rev.clone()))).unwrap();
        assert!(again.same && again.screens.is_empty() && again.rev == board.rev);
        trek.press(cx, "backspace");
        saved(&trek, cx, |b| b.frames.len() == 3);
        let changed = phone(&trek, cx, one(Some(board.rev.clone()))).unwrap();
        assert!(!changed.same && changed.screens.len() == 3 && changed.rev != board.rev);
        // A phone's looking moves nothing here.
        let here = at(&trek, cx);
        phone(&trek, cx, one(None)).unwrap();
        assert_eq!(at(&trek, cx), here);
    });
}

#[test]
fn a_phone_gets_a_boards_own_pictures_by_their_ids_alone() {
    run(async |cx| {
        a_board();
        let outside = designs::designs_dir().join("outside.png");
        image::RgbaImage::new(8, 8).save(&outside).unwrap();
        let trek = show(cx);
        let ask = |board: &str, picture: &str, max_px: u32| {
            let req = tr::DesignPictureRequest {
                board_id: board.into(),
                picture: picture.into(),
                max_px: Some(max_px),
                long: None,
            };
            move |reply| tr::HostRequest::DesignPicture { req, reply }
        };
        for (max, size) in [(360, (360, 225)), (780, (780, 487)), (1440, (1440, 900))] {
            let made = phone(&trek, cx, ask("museum", "f0", max)).unwrap();
            assert_eq!((made.width, made.height), size);
            assert_eq!(
                (made.mime.as_str(), made.picture.as_str()),
                ("image/jpeg", "f0")
            );
        }
        let board = saved(&trek, cx, |b| b.frames.len() == 4);
        assert_eq!(board.frames[0].id, "f0");
        let dir = designs::designs_dir().join("museum");
        let whole = dir.to_string_lossy().into_owned();
        for (board, picture) in [
            ("museum", "f9"),
            ("museum", ""),
            ("museum", "../f0"),
            ("museum", "f0/../f1"),
            ("museum", "../../../outside.png"),
            ("museum/../museum", "f0"),
            ("../designs/museum", "f0"),
            (".", "f0"),
            ("", "f0"),
            ("outside.png", "f0"),
            (&whole, "f0"),
        ] {
            let err = phone(&trek, cx, ask(board, picture, 360)).unwrap_err();
            assert_eq!(err.code, tr::ErrorCode::NotFound, "{board:?} {picture:?}");
            assert!(!err.message.contains("museum"), "{}", err.message);
        }
    });
}

#[test]
fn nothing_is_sent_to_a_boards_chat_from_a_phone() {
    run(async |cx| {
        a_board();
        let trek = show(cx);
        let dir = designs::designs_dir().join("museum");
        let chat = trek
            .update(cx, |ws, cx| ws.board_thread("Museum", &dir, cx))
            .unwrap();
        let req = tr::SendRequest {
            thread_id: chat,
            text: "Larger".into(),
            mode: None,
            images: vec![],
            consult: None,
            files: vec![],
            shows_steers: false,
        };
        let err = phone(&trek, cx, |reply| tr::HostRequest::Send { req, reply }).unwrap_err();
        assert_eq!(err.code, tr::ErrorCode::Conflict);
    });
}

/// What was copied, once the board has said something about it.
fn copied(trek: &Trek, cx: &mut TestAppContext, key: &str) -> String {
    let view = view(trek, cx);
    let before = cx.read(|cx| view.read(cx).said().to_string());
    trek.press(cx, key);
    for _ in 0..400 {
        cx.run_until_parked();
        let said = cx.read(|cx| view.read(cx).said().to_string());
        if said != before {
            return said;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("{key} said nothing after {before:?}");
}

/// A screen goes on the clipboard as its picture or as its page, and a picture that has no page
/// says so instead of copying nothing.
#[test]
fn a_screen_is_copied_as_a_picture_or_as_html() {
    run(async |cx| {
        a_board_with(with_style);
        let trek = show(cx);
        assert_eq!(at(&trek, cx), "Home");
        let said = copied(&trek, cx, "secondary-c");
        assert!(said.contains("Home"), "{said}");
        let item = cx.read_from_clipboard().expect("something was copied");
        let picture = item.entries().iter().any(|e| match e {
            gpui_kit::ClipboardEntry::Image(i) => i.bytes.starts_with(b"\x89PNG"),
            _ => false,
        });
        assert!(picture, "the picture itself");

        copied(&trek, cx, "secondary-shift-c");
        let html = cx.read_from_clipboard().and_then(|c| c.text()).unwrap();
        assert!(html.contains("<h1>Home</h1>"), "{html}");

        // Tickets was brought in as a picture.
        trek.press(cx, "right");
        assert_eq!(at(&trek, cx), "Tickets");
        let said = copied(&trek, cx, "secondary-shift-c");
        assert!(said.contains("Tickets"), "{said}");
        let still = cx.read_from_clipboard().and_then(|c| c.text()).unwrap();
        assert_eq!(still, html, "what was copied before stays");
    });
    // So does a version, while they're looked at.
    run(async |cx| {
        a_board_with(with_takes);
        let trek = show(cx);
        trek.press(cx, "right");
        trek.press(cx, "down");
        trek.press(cx, "enter");
        trek.render(cx);
        let of = at(&trek, cx);
        assert_eq!(of, "The print, whole");
        let said = copied(&trek, cx, "secondary-c");
        assert!(said.contains(&of), "{said}");
    });
}

/// Press at `from`, go to `to` and let go.
fn drag(
    trek: &Trek,
    cx: &mut TestAppContext,
    from: gpui_kit::Point<gpui_kit::Pixels>,
    to: gpui_kit::Point<gpui_kit::Pixels>,
) {
    drag_with(trek, cx, from, to, Default::default())
}

fn drag_with(
    trek: &Trek,
    cx: &mut TestAppContext,
    from: gpui_kit::Point<gpui_kit::Pixels>,
    to: gpui_kit::Point<gpui_kit::Pixels>,
    modifiers: gpui_kit::Modifiers,
) {
    use gpui_kit::{MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PlatformInput};
    trek.window(cx, |window, cx| {
        for input in [
            PlatformInput::MouseDown(MouseDownEvent {
                button: MouseButton::Left,
                position: from,
                modifiers,
                click_count: 1,
                first_mouse: false,
            }),
            PlatformInput::MouseMove(MouseMoveEvent {
                position: to,
                pressed_button: Some(MouseButton::Left),
                modifiers,
            }),
            PlatformInput::MouseUp(MouseUpEvent {
                button: MouseButton::Left,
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

/// Trek's sidebar is put away while a board is open, by itself, and is as it was after that.
#[test]
fn a_board_puts_the_sidebar_away_and_gives_it_back() {
    run(async |cx| {
        a_board();
        let trek = open(cx);
        let settled = |cx: &mut TestAppContext| {
            for _ in 0..3 {
                trek.render(cx);
                cx.run_until_parked();
            }
            trek.visible(cx, "sidebar")
        };
        let go = |to: Route, cx: &mut TestAppContext| {
            trek.update(cx, |ws, cx| ws.navigate(to, cx));
        };
        assert!(settled(cx));
        go(Route::Designs, cx);
        assert!(!settled(cx), "the board has the window");
        go(Route::Notes, cx);
        assert!(settled(cx), "it's back");
        // Its button and its key still bring it out beside a board, for as long as one is there.
        go(Route::Designs, cx);
        assert!(!settled(cx));
        trek.click(cx, "toggle-sidebar");
        assert!(settled(cx));
        trek.press(cx, "secondary-b");
        assert!(!settled(cx));
        trek.press(cx, "secondary-b");
        assert!(settled(cx));
        go(Route::Notes, cx);
        go(Route::Designs, cx);
        assert!(!settled(cx), "each time anew");
        // One that was folded before stays so.
        go(Route::Notes, cx);
        trek.press(cx, "secondary-b");
        assert!(!settled(cx));
        go(Route::Designs, cx);
        trek.press(cx, "secondary-b");
        assert!(settled(cx));
        go(Route::Notes, cx);
        assert!(!settled(cx), "it was folded there");
    });
}

/// The list of pages is walked with the arrows, and the view follows.
#[test]
fn the_list_of_pages_is_walked_and_folds() {
    run(async |cx| {
        a_board();
        let trek = show(cx);
        assert!(trek.visible(cx, "designs-pages"), "there's room for it");
        trek.press(cx, "l");
        trek.render(cx);
        let (role, on, _) = heard(&trek, cx);
        assert_eq!((role, on.as_str()), (Role::ListBoxOption, "Home"));
        // A menu opened from there has the arrows and Esc, and the list stays where it is.
        trek.press(cx, "n");
        trek.press(cx, "down");
        trek.render(cx);
        let view = view(&trek, cx);
        assert!(trek.visible(cx, "designs-menu"));
        assert_eq!(cx.read(|cx| view.read(cx).menu_row()), Some(1));
        assert_eq!(at(&trek, cx), "Home");
        trek.press(cx, "escape");
        trek.render(cx);
        assert!(!trek.visible(cx, "designs-menu"));
        trek.press(cx, "l");
        for name in ["Tickets", "Visit", "Tickets on a phone"] {
            trek.press(cx, "down");
            trek.render(cx);
            assert_eq!(at(&trek, cx), name);
            assert!(cx.read(|cx| view.read(cx).picked_in_view()), "{name}");
        }
        assert_eq!(heard(&trek, cx).1, "Tickets on a phone");
        trek.press(cx, "down");
        assert_eq!(at(&trek, cx), "Tickets on a phone", "the last one stays");
        // Return is back on the board, on that page.
        trek.press(cx, "enter");
        trek.press(cx, "up");
        assert_eq!(at(&trek, cx), "Tickets");
        // A click goes to a page.
        trek.click(cx, "designs-page-f2");
        assert_eq!(at(&trek, cx), "Visit");
        // What's to find is written in the list, which has only what's found.
        trek.press(cx, "secondary-f");
        trek.render(cx);
        trek.type_text(cx, "phone");
        trek.render(cx);
        assert!(trek.visible(cx, "designs-page-f3") && !trek.visible(cx, "designs-page-f0"));
        assert!(trek.visible(cx, "designs-message"), "the box stays");
        trek.press(cx, "escape");
        trek.render(cx);
        // Folded, it's its name, and `L` brings it back.
        trek.click(cx, "designs-pages-fold");
        trek.render(cx);
        assert!(!trek.visible(cx, "designs-pages") && trek.visible(cx, "designs-pages-folded"));
        trek.press(cx, "l");
        trek.render(cx);
        assert!(trek.visible(cx, "designs-pages"));
        // One page that's open has all of the pane.
        trek.press(cx, "enter");
        trek.press(cx, "enter");
        trek.render(cx);
        assert!(is_open(&trek, cx));
        assert!(!trek.visible(cx, "designs-pages") && !trek.visible(cx, "designs-tools"));
    });
}

/// The hand moves the view and leaves the pages where they are; Space is the hand while it's held.
#[test]
fn the_hand_moves_the_view_and_no_page() {
    run(async |cx| {
        a_board();
        let trek = show(cx);
        let more = |cx: &mut TestAppContext| {
            let at = trek.bounds(cx, "designs-more").expect("a page is picked");
            at.origin
        };
        let pull = |cx: &mut TestAppContext| {
            let from = more(cx) + gpui_kit::point(px(-120.), px(160.));
            drag(&trek, cx, from, from + gpui_kit::point(px(-90.), px(40.)));
        };
        let x = |b: &Board| b.frame("f0").unwrap().x;
        trek.press(cx, "h");
        let was = more(cx);
        pull(cx);
        let by = more(cx) - was;
        assert!((by.y - px(40.)).abs() < px(1.5), "{by:?}");
        assert_eq!(x(&on_disk()), 0.);
        assert_eq!(at(&trek, cx), "Home", "still the one that's picked");
        // The same with Space held, and only then.
        trek.press(cx, "v");
        let space = gpui_kit::Keystroke::parse("space").unwrap();
        let held = |down: bool, cx: &mut TestAppContext| {
            let keystroke = space.clone();
            trek.window(cx, |window, cx| {
                window.dispatch_event(
                    match down {
                        true => gpui_kit::PlatformInput::KeyDown(gpui_kit::KeyDownEvent {
                            keystroke,
                            is_held: false,
                            prefer_character_input: false,
                        }),
                        false => gpui_kit::PlatformInput::KeyUp(gpui_kit::KeyUpEvent { keystroke }),
                    },
                    cx,
                );
            });
            trek.render(cx);
        };
        held(true, cx);
        let was = more(cx);
        pull(cx);
        assert!((more(cx).y - was.y - px(40.)).abs() < px(1.5));
        held(false, cx);
        assert_eq!(x(&on_disk()), 0.);
        // Let go of in the message box it's let go of too, and the arrow takes the page along.
        trek.window(cx, |window, _| window.activate_window());
        trek.render(cx);
        held(true, cx);
        trek.click(cx, "designs-message");
        trek.render(cx);
        held(false, cx);
        pull(cx);
        let once = x(&saved(&trek, cx, |b| x(b) < -50.));
        // So it is where the board doesn't hear of it, as the keyboard has gone elsewhere.
        held(true, cx);
        trek.window(cx, |window, cx| window.blur(cx));
        trek.render(cx);
        pull(cx);
        saved(&trek, cx, |b| x(b) < once - 50.);
    });
}

/// Pages belong together because somebody said so: the list and the board have the name, a press
/// on it picks them all, and nothing takes them out again.
#[test]
fn pages_are_put_in_a_group_and_taken_out() {
    run(async |cx| {
        a_board();
        let trek = show(cx);
        let group = |b: &Board, id: &str| b.frame(id).unwrap().group.clone();
        trek.press(cx, "shift-right");
        trek.press(cx, "secondary-g");
        trek.render(cx);
        trek.type_text(cx, "Tickets shop");
        trek.press(cx, "enter");
        let board = saved(&trek, cx, |b| group(b, "f1").is_some());
        assert_eq!(group(&board, "f0").as_deref(), Some("Tickets shop"));
        assert_eq!(group(&board, "f2"), None);
        trek.render(cx);
        // Folded from the list, its pages aren't in it.
        assert!(trek.visible(cx, "designs-page-f0"));
        trek.press(cx, "escape");
        trek.press(cx, "l");
        for key in ["left", "left"] {
            trek.press(cx, key);
        }
        trek.render(cx);
        assert_eq!(heard(&trek, cx).1, "Tickets shop, 2 pages");
        assert!(!trek.visible(cx, "designs-page-f0") && trek.visible(cx, "designs-page-f2"));
        trek.press(cx, "right");
        trek.render(cx);
        assert!(trek.visible(cx, "designs-page-f0"));
        trek.press(cx, "enter");
        trek.press(cx, "escape");
        // With the picked page folded away the list is at its group, and there the keys for the
        // whole board still are.
        trek.press(cx, "l");
        trek.render(cx);
        assert_eq!(heard(&trek, cx).1, "Tickets shop, 2 pages");
        trek.press(cx, "backspace");
        trek.press(cx, "right");
        trek.press(cx, "secondary-f");
        trek.render(cx);
        trek.type_text(cx, "home");
        trek.render(cx);
        assert!(trek.visible(cx, "designs-page-f0") && !trek.visible(cx, "designs-page-f2"));
        // Nothing folds while only what's found is there, and Esc from the list ends the finding.
        trek.click(cx, ("designs-group", 0usize));
        trek.press(cx, "escape");
        trek.render(cx);
        assert!(trek.visible(cx, "designs-page-f0") && trek.visible(cx, "designs-page-f2"));
        // A press on its name on the board picks them all.
        let view = view(&trek, cx);
        trek.press(cx, "1");
        trek.render(cx);
        let name = cx.read(|cx| view.read(cx).group_at("Tickets shop"));
        let name = name.expect("its name is drawn").center();
        drag(&trek, cx, name, name);
        assert_eq!(
            cx.read(|cx| view.read(cx).picked_names()),
            ["Home", "Tickets"]
        );
        // With Shift they come to what's picked already.
        trek.click(cx, "designs-page-f2");
        trek.press(cx, "1");
        trek.render(cx);
        let name = cx.read(|cx| view.read(cx).group_at("Tickets shop"));
        let name = name.expect("its name is drawn").center();
        drag_with(&trek, cx, name, name, gpui_kit::Modifiers::shift());
        assert_eq!(
            cx.read(|cx| view.read(cx).picked_names()),
            ["Visit", "Home", "Tickets"]
        );
        drag(&trek, cx, name, name);
        // From far out too, as nothing is where it goes.
        for _ in 0..12 {
            trek.press(cx, "-");
        }
        trek.render(cx);
        let (name, zoom) = cx.read(|cx| {
            let view = view.read(cx);
            (view.group_at("Tickets shop"), view.title_words().1)
        });
        let zoom: u32 = zoom.trim_end_matches('%').parse().unwrap();
        assert!(zoom < 16 && name.is_some(), "at {zoom}%");
        // Asked for and left alone, or with another page picked meanwhile, nothing changes hands.
        trek.press(cx, "secondary-g");
        trek.render(cx);
        trek.type_text(cx, "Entrance");
        trek.click(cx, "designs-page-f2");
        let board = saved(&trek, cx, |b| group(b, "f0").as_deref() == Some("Entrance"));
        assert_eq!(group(&board, "f1").as_deref(), Some("Entrance"));
        assert_eq!(group(&board, "f2"), None);
        trek.press(cx, "secondary-z");
        saved(&trek, cx, |b| {
            group(b, "f0").as_deref() == Some("Tickets shop")
        });
        // Undone, and once more by hand.
        trek.press(cx, "secondary-z");
        saved(&trek, cx, |b| group(b, "f0").is_none());
        trek.press(cx, "secondary-shift-z");
        saved(&trek, cx, |b| group(b, "f0").is_some());
        trek.press(cx, "secondary-a");
        trek.press(cx, "secondary-g");
        trek.render(cx);
        trek.press(cx, "backspace");
        trek.press(cx, "enter");
        saved(&trek, cx, |b| b.frames.iter().all(|f| f.group.is_none()));
    });
}

/// The title bar counts what's new, and leads from one to the next.
#[test]
fn the_title_counts_how_pages_stand_and_leads_to_them() {
    run(async |cx| {
        a_board_with(|kept| {
            for n in [1, 3] {
                kept.board.frames[n].fresh = true;
            }
        });
        let trek = show(cx);
        assert!(trek.visible(cx, "designs-n-new"));
        assert!(!trek.visible(cx, "designs-n-working") && !trek.visible(cx, "designs-n-need-you"));
        let first = at(&trek, cx);
        trek.click(cx, "designs-n-new");
        trek.render(cx);
        let next = at(&trek, cx);
        assert_ne!(first, next);
        assert!(
            ["Tickets", "Tickets on a phone"].contains(&next.as_str()),
            "{next}"
        );
        // One page that's open has the title to itself.
        trek.press(cx, "1");
        trek.press(cx, "escape");
        trek.render(cx);
        let one_left = trek.visible(cx, "designs-n-new");
        trek.press(cx, "enter");
        trek.render(cx);
        assert!(one_left && is_open(&trek, cx));
        assert!(!trek.visible(cx, "designs-n-new"));
    });
}
