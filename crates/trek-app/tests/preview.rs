//! Attachments up close: the composer's thumbnails and a sent message's images open the in-app
//! preview, which steps through them, zooms, copies and takes them out of the outbox.

mod common;

use common::{Trek, open, run};
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{ClipboardEntry, TestAppContext, point, px};
use std::path::{Path, PathBuf};
use trek_app::picture_size::held;
use trek_app::workspace::Route;
use trek_core::RunState;
use trek_core::store::Item;

/// A `w`×`h` PNG named `name` in the project.
fn png(trek: &Trek, name: &str, w: u32, h: u32) -> PathBuf {
    let path = trek.project.join(name);
    image::RgbaImage::from_pixel(w, h, image::Rgba([90, 140, 200, 255]))
        .save(&path)
        .expect("png");
    path
}

/// Attach `paths` to the main composer, as a drop or paste does.
fn attach(trek: &Trek, cx: &mut TestAppContext, paths: &[PathBuf]) {
    let composer = cx.read(|cx| trek.root.read(cx).composer.clone());
    composer.update(cx, |c, cx| {
        paths.iter().for_each(|p| c.attach_image(p.clone(), cx))
    });
    trek.render(cx);
}

fn outbox(trek: &Trek, cx: &TestAppContext) -> Vec<PathBuf> {
    cx.read(|cx| trek.root.read(cx).composer.read(cx).attached().0)
}

/// The image the preview shows and whether it's at actual pixels; `None` while it's closed.
fn showing(trek: &Trek, cx: &TestAppContext) -> Option<(PathBuf, bool)> {
    cx.read(|cx| trek.root.read(cx).preview.read(cx).current())
}

fn shown(trek: &Trek, cx: &TestAppContext) -> Option<PathBuf> {
    showing(trek, cx).map(|(p, _)| p)
}

#[test]
fn a_thumbnail_previews_the_outbox_from_that_image() {
    run(async |cx| {
        let trek = open(cx);
        let images = [
            png(&trek, "a.png", 40, 30),
            png(&trek, "b.png", 60, 40),
            png(&trek, "c.png", 20, 20),
        ];
        attach(&trek, cx, &images);
        assert!(!trek.visible(cx, "attachment-preview"));

        trek.click(cx, ("attachment", 1usize));
        assert!(trek.visible(cx, "attachment-preview"));
        assert_eq!(shown(&trek, cx).as_deref(), Some(images[1].as_path()));
        assert!(
            trek.visible(cx, "preview-remove"),
            "the outbox's images can be taken out from here"
        );
        assert!(
            trek.visible(cx, ("preview-thumb", 2usize)),
            "a filmstrip for several"
        );

        // → and ← step through them, round the ends; the filmstrip goes straight to one.
        trek.press(cx, "right");
        assert_eq!(shown(&trek, cx).as_deref(), Some(images[2].as_path()));
        trek.press(cx, "right");
        assert_eq!(shown(&trek, cx).as_deref(), Some(images[0].as_path()));
        trek.press(cx, "left");
        assert_eq!(shown(&trek, cx).as_deref(), Some(images[2].as_path()));
        trek.click(cx, ("preview-thumb", 1usize));
        assert_eq!(shown(&trek, cx).as_deref(), Some(images[1].as_path()));
        // The chevrons are up with the pointer over the image (not only beside it), and step too.
        trek.window(cx, |window, cx| window.hover("preview-image", cx));
        assert!(trek.visible(cx, "preview-next"));
        trek.click(cx, "preview-next");
        assert_eq!(shown(&trek, cx).as_deref(), Some(images[2].as_path()));
        trek.click(cx, "preview-prev");
        assert_eq!(shown(&trek, cx).as_deref(), Some(images[1].as_path()));
        assert!(
            trek.visible(cx, "attachment-preview"),
            "a click on a chevron isn't one beside the image"
        );

        // Esc puts it away and the keyboard is back in the composer.
        trek.press(cx, "escape");
        assert!(!trek.visible(cx, "attachment-preview"));
        assert_eq!(shown(&trek, cx), None);
        trek.type_text(cx, "with these");
        assert_eq!(trek.composer_text(cx), "with these");
        assert_eq!(
            outbox(&trek, cx),
            images,
            "looking doesn't change what goes"
        );
    });
}

#[test]
fn remove_in_the_preview_takes_it_out_of_the_outbox() {
    run(async |cx| {
        let trek = open(cx);
        let images = [png(&trek, "a.png", 40, 30), png(&trek, "b.png", 60, 40)];
        attach(&trek, cx, &images);
        trek.click(cx, ("attachment", 0usize));
        trek.click(cx, "preview-remove");
        assert_eq!(outbox(&trek, cx), [images[1].clone()]);
        assert_eq!(
            shown(&trek, cx).as_deref(),
            Some(images[1].as_path()),
            "the next one shows"
        );
        trek.render(cx);
        assert!(
            !trek.visible(cx, ("attachment", 1usize)),
            "the strip has one thumbnail left"
        );
        // The last one out closes it.
        trek.click(cx, "preview-remove");
        assert!(outbox(&trek, cx).is_empty());
        assert!(!trek.visible(cx, "attachment-preview"));
    });
}

#[test]
fn the_x_on_a_thumbnail_still_removes_without_previewing() {
    run(async |cx| {
        let trek = open(cx);
        let images = [png(&trek, "a.png", 40, 30), png(&trek, "b.png", 60, 40)];
        attach(&trek, cx, &images);
        // The × shows under the pointer.
        trek.window(cx, |window, cx| window.hover(("attachment", 0usize), cx));
        trek.click(cx, ("att-x", 0usize));
        assert_eq!(outbox(&trek, cx), [images[1].clone()]);
        assert!(!trek.visible(cx, "attachment-preview"));
    });
}

#[test]
fn a_sent_messages_image_previews_in_app() {
    run(async |cx| {
        let trek = open(cx);
        let image = png(&trek, "shot.png", 80, 50);
        attach(&trek, cx, std::slice::from_ref(&image));
        let id = trek.send(cx, "what's wrong here?");
        trek.wait_done(cx, &id, RunState::Idle).await;
        // Back up to the message, above the answer.
        trek.thread_view(cx).update(cx, |v, cx| v.scroll_to_top(cx));
        trek.render(cx);
        let ix = trek.item_ix(cx, &id, |i| matches!(i, Item::User { .. }));
        trek.click(cx, ("user-img", ix * 100));
        assert!(
            trek.visible(cx, "attachment-preview"),
            "it opens here, not in another app"
        );
        assert_eq!(shown(&trek, cx).as_deref(), Some(image.as_path()));
        assert!(
            !trek.visible(cx, "preview-remove"),
            "a sent image isn't the outbox's to take out"
        );
        assert!(
            !trek.visible(cx, ("preview-thumb", 0usize)),
            "no filmstrip for one"
        );
        // ⌘W puts the preview away, not the thread's tab under it.
        trek.press(cx, "secondary-w");
        assert!(!trek.visible(cx, "attachment-preview"));
        assert_eq!(trek.thread_id(cx), id);
    });
}

#[test]
fn a_big_image_fits_and_zooms_to_actual_pixels() {
    run(async |cx| {
        let trek = open(cx);
        // Far bigger than the 1280×820 window at any scale.
        let big = png(&trek, "big.png", 4000, 2600);
        attach(&trek, cx, std::slice::from_ref(&big));
        trek.click(cx, ("attachment", 0usize));
        assert_eq!(
            showing(&trek, cx),
            Some((big.clone(), false)),
            "fit to the window first"
        );
        let fit = trek.bounds(cx, "preview-image").expect("drawn");
        assert!(fit.size.width < px(1280.) && fit.size.height < px(820.));
        assert!(trek.visible(cx, "preview-name") && trek.visible(cx, "preview-meta"));

        trek.press(cx, "space");
        assert_eq!(showing(&trek, cx), Some((big.clone(), true)));
        trek.press(cx, "secondary-0");
        assert_eq!(showing(&trek, cx), Some((big.clone(), false)));
        // A click on the image zooms too, and Esc closes from actual pixels.
        trek.click(cx, "preview-image");
        assert_eq!(showing(&trek, cx), Some((big.clone(), true)));
        trek.press(cx, "escape");
        assert_eq!(showing(&trek, cx), None);
    });
}

/// Two fingers `delta` further apart at `at` (a tenth larger: 0.1).
fn pinch(trek: &Trek, cx: &mut TestAppContext, at: gpui_kit::Point<gpui_kit::Pixels>, delta: f32) {
    let pinch = gpui_kit::PinchEvent {
        position: at,
        delta,
        ..Default::default()
    };
    trek.window(cx, |window, cx| {
        _ = window.dispatch_event(gpui_kit::InputEvent::to_platform_input(pinch), cx)
    });
    trek.render(cx);
}

fn wheel(
    trek: &Trek,
    cx: &mut TestAppContext,
    by: gpui_kit::Point<gpui_kit::Pixels>,
    control: bool,
) {
    let wheel = gpui_kit::ScrollWheelEvent {
        position: point(px(640.), px(400.)),
        delta: gpui_kit::ScrollDelta::Pixels(by),
        modifiers: gpui_kit::Modifiers {
            control,
            ..Default::default()
        },
        ..Default::default()
    };
    trek.window(cx, |window, cx| {
        _ = window.dispatch_event(gpui_kit::InputEvent::to_platform_input(wheel), cx)
    });
    trek.render(cx);
}

#[test]
fn keys_zoom_the_picture_and_not_the_interface() {
    run(async |cx| {
        let trek = open(cx);
        let images = [
            png(&trek, "big.png", 4000, 2600),
            png(&trek, "icon.png", 16, 16),
        ];
        attach(&trek, cx, &images);
        trek.click(cx, ("attachment", 0usize));
        let wide = |cx: &mut TestAppContext| {
            trek.render(cx);
            let drawn = trek.bounds(cx, "preview-image").expect("drawn");
            drawn.size.width.as_f32()
        };
        let fit = wide(cx);
        for (larger, smaller, back) in [
            ("secondary-=", "secondary--", "secondary-0"),
            ("secondary-+", "secondary--", "secondary-0"),
            ("=", "-", "0"),
            ("+", "-", "0"),
        ] {
            trek.press(cx, larger);
            assert!((wide(cx) / fit - 1.25).abs() < 0.01, "{larger}");
            trek.press(cx, smaller);
            assert_eq!(wide(cx), fit, "{smaller}");
            // No smaller than fits.
            trek.press(cx, smaller);
            assert_eq!(wide(cx), fit, "{smaller}");
            trek.press(cx, larger);
            trek.press(cx, larger);
            assert!(wide(cx) > fit * 1.5);
            trek.press(cx, back);
            assert_eq!(wide(cx), fit, "{back}");
        }
        // The View menu's and the palette's, and whatever keys those were given.
        trek.window(cx, |window, cx| {
            window.dispatch_action(Box::new(trek_app::ZoomIn), cx)
        });
        cx.run_until_parked();
        assert!(wide(cx) > fit);
        assert_eq!(cx.read(trek_app::zoom::current), 1., "the interface stays");

        // The next picture starts as it fits, and a small one zooms too.
        trek.press(cx, "right");
        assert_eq!(showing(&trek, cx), Some((images[1].clone(), false)));
        let small = wide(cx);
        trek.press(cx, "secondary-=");
        assert!(wide(cx) > small);
        trek.press(cx, "left");
        assert_eq!(wide(cx), fit);

        // Put away, the keys are the interface's again.
        trek.press(cx, "escape");
        trek.press(cx, "secondary-=");
        assert_eq!(cx.read(trek_app::zoom::current), 1.1);
    });
}

#[test]
fn a_pinch_zooms_at_the_fingers_and_two_fingers_pan() {
    run(async |cx| {
        let trek = open(cx);
        let big = png(&trek, "big.png", 4000, 2600);
        attach(&trek, cx, std::slice::from_ref(&big));
        trek.click(cx, ("attachment", 0usize));
        let drawn = |cx: &mut TestAppContext| {
            trek.render(cx);
            trek.bounds(cx, "preview-image").expect("drawn")
        };
        let fit = drawn(cx);
        let at = point(px(500.), px(300.));
        let under = |b: gpui_kit::Bounds<gpui_kit::Pixels>| {
            (
                (at.x - b.origin.x) / b.size.width,
                (at.y - b.origin.y) / b.size.height,
            )
        };
        // It stays in the middle until it's as wide as the window.
        pinch(&trek, cx, at, 0.5);
        let covers = drawn(cx);
        assert!((covers.size.width / fit.size.width - 1.5).abs() < 0.01);
        for _ in 0..8 {
            pinch(&trek, cx, at, 0.1);
        }
        let near = drawn(cx);
        assert!(near.size.width > fit.size.width * 3.);
        let (was, now) = (under(covers), under(near));
        assert!(
            (was.0 - now.0).abs() < 0.002 && (was.1 - now.1).abs() < 0.002,
            "{was:?} {now:?}"
        );
        // Both ways at once.
        wheel(&trek, cx, point(px(-30.), px(-20.)), false);
        let panned = drawn(cx);
        assert_eq!(panned.size, near.size);
        let by = panned.origin - near.origin;
        assert!((by.x + px(30.)).abs() < px(1.) && (by.y + px(20.)).abs() < px(1.));
        // Together again, and further than it goes.
        for _ in 0..30 {
            pinch(&trek, cx, at, -0.1);
        }
        assert_eq!(drawn(cx), fit);
        // A click still goes to actual pixels, and from any zoom back.
        trek.click(cx, "preview-image");
        assert_eq!(showing(&trek, cx), Some((big, true)));
        pinch(&trek, cx, at, 0.5);
        trek.click(cx, "attachment-preview");
        assert_eq!(drawn(cx), fit);
    });
}

#[test]
fn ctrl_and_the_wheel_zoom_except_on_a_mac() {
    run(async |cx| {
        let trek = open(cx);
        let big = png(&trek, "big.png", 4000, 2600);
        attach(&trek, cx, std::slice::from_ref(&big));
        trek.click(cx, ("attachment", 0usize));
        let wide = |cx: &mut TestAppContext| {
            let drawn = trek.bounds(cx, "preview-image").expect("drawn");
            drawn.size.width
        };
        let fit = wide(cx);
        let turn = |cx: &mut TestAppContext, mac: bool, by: f32| {
            trek_app::keys::with_mac(mac, || wheel(&trek, cx, point(px(0.), px(by)), true));
            wide(cx)
        };
        assert_eq!(turn(cx, true, 60.), fit);
        let once = turn(cx, false, 60.);
        assert!(once > fit);
        // Zoomed, it zooms on and doesn't scroll.
        let twice = turn(cx, false, 60.);
        assert!((twice / once - once / fit).abs() < 0.01);
        assert!(turn(cx, false, -600.) == fit);
    });
}

#[test]
fn a_small_image_isnt_blown_up_and_a_click_beside_it_closes() {
    run(async |cx| {
        let trek = open(cx);
        let icon = png(&trek, "icon.png", 16, 16);
        attach(&trek, cx, std::slice::from_ref(&icon));
        trek.click(cx, ("attachment", 0usize));
        let drawn = trek.bounds(cx, "preview-image").expect("drawn");
        assert!(
            drawn.size.width <= px(16.),
            "at most actual size: {drawn:?}"
        );
        // Nothing to zoom to.
        trek.press(cx, "space");
        assert_eq!(showing(&trek, cx), Some((icon.clone(), false)));
        // A click on the image keeps it up; one beside it puts it away.
        trek.click(cx, "preview-image");
        assert_eq!(showing(&trek, cx), Some((icon, false)));
        trek.window(cx, |window, cx| {
            window.click_at("attachment-preview", point(px(200.), px(400.)), cx)
        });
        cx.run_until_parked();
        assert_eq!(showing(&trek, cx), None);
    });
}

#[test]
fn copy_puts_the_image_on_the_clipboard() {
    run(async |cx| {
        let trek = open(cx);
        let image = png(&trek, "a.png", 40, 30);
        attach(&trek, cx, std::slice::from_ref(&image));
        trek.click(cx, ("attachment", 0usize));
        trek.click(cx, "preview-copy");
        let item = cx.read_from_clipboard().expect("copied");
        let copied = item.entries().iter().find_map(|e| {
            if let ClipboardEntry::Image(i) = e {
                Some(i.bytes().to_vec())
            } else {
                None
            }
        });
        assert_eq!(copied, Some(std::fs::read(&image).unwrap()));
    });
}

#[test]
fn files_trek_cant_draw_go_to_quick_look() {
    run(async |cx| {
        let trek = open(cx);
        let pdf = trek.project.join("spec.pdf");
        std::fs::write(&pdf, b"%PDF-1.4").unwrap();
        let png = png(&trek, "a.png", 40, 30);
        trek_app::image_preview::QUICK_LOOKED.with(|q| q.borrow_mut().clear());
        let list = vec![png.clone(), pdf.clone()];
        trek.window(cx, |window, cx| {
            trek_app::image_preview::open(list.clone(), 1, window, cx)
        });
        cx.run_until_parked();
        assert!(!trek.visible(cx, "attachment-preview"));
        assert_eq!(
            trek_app::image_preview::QUICK_LOOKED.with(|q| q.borrow().clone()),
            [pdf.clone()]
        );
        // From the image, the PDF isn't in the list to step to.
        trek.window(cx, |window, cx| {
            trek_app::image_preview::open(list, 0, window, cx)
        });
        trek.render(cx);
        assert!(trek.visible(cx, "attachment-preview"));
        assert!(
            !trek.visible(cx, ("preview-thumb", 0usize)),
            "the image alone, no filmstrip"
        );
        assert!(
            trek_app::image_preview::showable(&png)
                && !trek_app::image_preview::showable(Path::new("/nope.png"))
        );
    });
}

#[test]
fn a_long_picture_is_its_top_in_an_answer_and_scrolls_when_opened() {
    run(async |cx| {
        let trek = open(cx);
        // A page's full-length screenshot and a phone's screen.
        let page = png(&trek, "page.png", 720, 4343);
        let phone = png(&trek, "phone.png", 590, 1278);
        let id = trek.send(cx, "show me the page");
        trek.wait_done(cx, &id, RunState::Idle).await;
        trek.update(cx, |ws, cx| {
            let live = ws.live.get_mut(&id).unwrap();
            live.items.push(Item::Assistant {
                text: "![The page](page.png)\n\n![The phone](phone.png)".into(),
            });
            live.revision += 1;
            cx.notify();
        });
        trek.render(cx);
        let drawn = |cx: &mut TestAppContext, path: &Path| {
            let id = gpui_kit::SharedString::from(format!("md-image-{}", path.display()));
            trek.bounds(cx, id).expect("drawn").size
        };
        // Its top, as wide as an answer's picture may be: it was 53 points wide.
        assert_eq!(drawn(cx, &page), gpui_kit::size(px(480.), px(320.)));
        let screen = drawn(cx, &phone);
        assert!(
            screen.height == px(320.) && screen.width < px(160.),
            "whole: {screen:?}"
        );

        let id = gpui_kit::SharedString::from(format!("md-image-{}", page.display()));
        // The text it's in takes the keys as it's pressed; the preview has them after.
        trek.click(cx, id);
        assert_eq!(showing(&trek, cx), Some((page.clone(), false)));
        let scrolled =
            |cx: &TestAppContext| cx.read(|cx| trek.root.read(cx).preview.read(cx).scrolled().y);
        // A point a pixel, from its top, under the header.
        let at = trek.bounds(cx, "preview-image").expect("drawn");
        assert_eq!(
            (at.size.width, at.origin.y, scrolled(cx)),
            (px(720.), px(52.), px(0.))
        );
        trek.press(cx, "down");
        assert_eq!(scrolled(cx), px(-60.));
        trek.press(cx, "pagedown");
        assert!(scrolled(cx) < px(-600.), "a page: {:?}", scrolled(cx));
        trek.press(cx, "end");
        let end = trek.bounds(cx, "preview-image").expect("drawn");
        assert!(
            scrolled(cx) < px(-3000.) && end.bottom() <= px(820.),
            "its foot: {end:?}"
        );
        trek.press(cx, "home");
        assert_eq!(scrolled(cx), px(0.));
        // It has no more pixels than that to show: a click leaves it as it is.
        trek.click(cx, "preview-image");
        assert_eq!(showing(&trek, cx), Some((page, false)));
        // One beside it puts it away.
        trek.press(cx, "down");
        trek.window(cx, |window, cx| {
            window.click_at("attachment-preview", point(px(120.), px(400.)), cx)
        });
        cx.run_until_parked();
        assert_eq!(showing(&trek, cx), None);
    });
}

#[test]
fn an_answers_picture_opens_among_the_others_of_its_reply() {
    run(async |cx| {
        let trek = open(cx);
        let [_, one, two, linked, named] = [
            ("earlier.png", 50),
            ("one.png", 60),
            ("two.png", 70),
            ("linked.png", 80),
            ("named.png", 90),
        ]
        .map(|(name, w)| png(&trek, name, w, 40));
        let id = trek.send(cx, "show me them");
        trek.wait_done(cx, &id, RunState::Idle).await;
        let say = |text: &str| Item::Assistant { text: text.into() };
        trek.update(cx, |ws, cx| {
            let live = ws.live.get_mut(&id).unwrap();
            // A picture of the reply before: its turn ended, so it isn't one of these.
            live.items.insert(1, say("![Earlier](earlier.png)"));
            // Two answers of one reply, with a picture twice, one that isn't there, one that's
            // only code, a link to one and the path of one.
            live.items
                .push(say("![One](one.png)\n\n```\n![no](earlier.png)\n```"));
            live.items.push(say(
                "![Two](two.png)\n\n![Gone](gone.png)\n\n![One again](one.png)\n\n\
                 [the third](linked.png) and `named.png`",
            ));
            live.revision += 1;
            cx.notify();
        });
        trek.render(cx);
        let at = |path: &Path| gpui_kit::SharedString::from(format!("md-image-{}", path.display()));
        trek.click(cx, at(&two));
        assert_eq!(shown(&trek, cx), Some(two.clone()));
        for next in [&linked, &named, &one, &two] {
            trek.press(cx, "right");
            assert_eq!(shown(&trek, cx).as_ref(), Some(next));
        }
        trek.press(cx, "left");
        assert_eq!(shown(&trek, cx), Some(one));
    });
}

#[test]
fn stepping_to_a_long_picture_starts_at_its_top() {
    run(async |cx| {
        let trek = open(cx);
        let images = [
            png(&trek, "one.png", 600, 4000),
            png(&trek, "two.png", 600, 4000),
            png(&trek, "three.png", 60, 40),
        ];
        attach(&trek, cx, &images);
        trek.click(cx, ("attachment", 0usize));
        let scrolled =
            |cx: &TestAppContext| cx.read(|cx| trek.root.read(cx).preview.read(cx).scrolled().y);
        trek.press(cx, "pagedown");
        assert!(scrolled(cx) < px(0.));
        trek.press(cx, "right");
        assert_eq!(shown(&trek, cx).as_deref(), Some(images[1].as_path()));
        assert_eq!(scrolled(cx), px(0.));
        // One that fits doesn't scroll.
        trek.press(cx, "right");
        trek.press(cx, "down");
        assert_eq!(scrolled(cx), px(0.));
    });
}

/// The images on show that fill the element `id` (inside its border), each by the
/// corners it's drawn with, in points.
fn corners_in(
    trek: &Trek,
    cx: &mut TestAppContext,
    id: impl Into<gpui_kit::ElementId>,
) -> Vec<gpui_kit::Corners<f32>> {
    let tile = trek.bounds(cx, id).expect("the tile");
    trek.window(cx, |window, _| {
        let scale = window.scale_factor();
        window
            .painted_polychrome_sprites()
            .iter()
            .filter(|s| {
                let at = |a: gpui_kit::ScaledPixels, b: gpui_kit::Pixels| {
                    (a.0 / scale - f32::from(b)).abs() <= 1.5
                };
                at(s.bounds.left(), tile.left())
                    && at(s.bounds.top(), tile.top())
                    && at(s.bounds.right(), tile.right())
                    && at(s.bounds.bottom(), tile.bottom())
            })
            .map(|s| s.corner_radii.map(|r| r.0 / scale))
            .collect()
    })
}

/// A picture in a rounded tile keeps inside the tile's round corners: in the composer, and above
/// the message it went with.
#[test]
fn a_pictures_corners_are_as_round_as_its_tiles() {
    run(async |cx| {
        let trek = open(cx);
        let image = png(&trek, "shot.png", 160, 100);
        attach(&trek, cx, std::slice::from_ref(&image));
        // The picture is read off the main thread, then drawn.
        cx.run_until_parked();
        trek.render(cx);
        let rounded = |found: Vec<gpui_kit::Corners<f32>>, place: &str| {
            assert!(!found.is_empty(), "{place}: its picture is on show");
            for c in found {
                let all = [c.top_left, c.top_right, c.bottom_right, c.bottom_left];
                // (Windows' controls have the smallest: 4, less the border.)
                assert!(all.iter().all(|r| *r >= 2.5), "{place}: {all:?}");
            }
        };
        rounded(corners_in(&trek, cx, ("attachment", 0usize)), "composer");

        let id = trek.send(cx, "what's wrong here?");
        trek.wait_done(cx, &id, RunState::Idle).await;
        trek.thread_view(cx).update(cx, |v, cx| v.scroll_to_top(cx));
        trek.render(cx);
        cx.run_until_parked();
        trek.render(cx);
        let ix = trek.item_ix(cx, &id, |i| matches!(i, Item::User { .. }));
        rounded(corners_in(&trek, cx, ("user-img", ix * 100)), "message");
    });
}

/// An answer says `text`; it's drawn once.
async fn answer(trek: &Trek, cx: &mut TestAppContext, text: &str) {
    let id = trek.send(cx, "show me");
    trek.wait_done(cx, &id, RunState::Idle).await;
    trek.update(cx, |ws, cx| {
        let live = ws.live.get_mut(&id).unwrap();
        live.items.push(Item::Assistant { text: text.into() });
        live.revision += 1;
        cx.notify();
    });
    trek.render(cx);
}

fn named(what: &str, path: impl std::fmt::Display) -> gpui_kit::SharedString {
    format!("md-image-{what}{path}").into()
}

/// Whether `id` comes to be drawn with nothing asking for a frame: the disk is read on a thread
/// of its own, so this waits in real time.
fn comes(trek: &Trek, cx: &mut TestAppContext, id: &gpui_kit::SharedString) -> bool {
    for _ in 0..400 {
        cx.run_until_parked();
        if trek.bounds(cx, id.clone()).is_some() {
            return true;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    false
}

/// A busy computer, iCloud or a network folder can take longer over a file than drawing waits.
#[test]
fn an_answers_picture_that_is_read_late_comes_by_itself() {
    run(async |cx| {
        let trek = open(cx);
        let late = png(&trek, "late.png", 300, 200);
        held::hold(&late);
        answer(&trek, cx, "![The lamp](late.png)").await;
        let said_it_cant = trek.bounds(cx, named("unshown-", "late.png")).is_some();
        held::release(&late);
        let id = named("", late.display());
        let came = comes(&trek, cx, &id);
        trek.render(cx);
        let drawn_again = trek.bounds(cx, id).is_some();
        assert!(
            came,
            "it never came (drawn again: {drawn_again}, said to be no picture: {said_it_cant})"
        );
        assert!(!said_it_cant, "it wasn't known yet");
    });
}

#[test]
fn every_picture_of_an_answer_comes_though_all_are_read_late() {
    run(async |cx| {
        let trek = open(cx);
        // Tall enough for all of them to be on screen.
        cx.simulate_window_resize(trek.window, gpui_kit::size(px(1280.), px(2600.)));
        let late: Vec<PathBuf> = (0..5)
            .map(|n| png(&trek, &format!("late {n}.png"), 90, 60))
            .collect();
        late.iter().for_each(|p| held::hold(p));
        let text: String = (0..5)
            .map(|n| format!("![Lamp {n}](late%20{n}.png)\n\n"))
            .collect();
        let began = std::time::Instant::now();
        answer(&trek, cx, &text).await;
        for path in &late {
            assert!(
                trek.bounds(cx, named("waiting-", path.display())).is_some(),
                "a quiet tile for {path:?} after {:?}",
                began.elapsed()
            );
        }
        for path in late.iter().rev() {
            held::release(path);
            assert!(comes(&trek, cx, &named("", path.display())), "{path:?}");
        }
        for path in &late {
            assert!(trek.bounds(cx, named("waiting-", path.display())).is_none());
        }
    });
}

/// A picture an agent names before it has written it, or while it does.
#[test]
fn a_picture_written_after_the_answer_comes_by_itself() {
    run(async |cx| {
        let trek = open(cx);
        let path = trek.project.join("soon.png");
        answer(&trek, cx, "![The lamp](soon.png)").await;
        let none = named("unshown-", "soon.png");
        assert!(trek.bounds(cx, none.clone()).is_some(), "not there yet");
        // Half of it: its header says how big it is, and it can't be drawn.
        let whole = trek.project.join("whole.png");
        image::RgbImage::from_fn(300, 200, |x, y| {
            image::Rgb([
                (x * y % 251) as u8,
                (x * 7 % 253) as u8,
                (y * 13 % 255) as u8,
            ])
        })
        .save(&whole)
        .unwrap();
        let bytes = std::fs::read(&whole).unwrap();
        std::fs::write(&path, &bytes[..bytes.len() / 2]).unwrap();
        let kept = |cx: &TestAppContext| cx.read(|cx| trek_app::pictures::kept(cx).small.0);
        // A pause that grows is between one look and the next.
        cx.executor()
            .advance_clock(std::time::Duration::from_secs(1));
        for _ in 0..20 {
            cx.run_until_parked();
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(trek.bounds(cx, none).is_some(), "it can't be drawn");
        assert_eq!(kept(cx), 0);
        std::fs::write(&path, &bytes).unwrap();
        cx.executor()
            .advance_clock(std::time::Duration::from_secs(4));
        assert!(comes(&trek, cx, &named("", path.display())));
        assert!(
            (0..400).any(|_| {
                cx.run_until_parked();
                std::thread::sleep(std::time::Duration::from_millis(10));
                kept(cx) == 1
            }),
            "and it's drawn"
        );
    });
}

#[test]
fn a_messages_tile_takes_its_pictures_shape_when_it_is_read_late() {
    run(async |cx| {
        let trek = open(cx);
        let wide = png(&trek, "wide.png", 160, 100);
        held::hold(&wide);
        attach(&trek, cx, std::slice::from_ref(&wide));
        let id = trek.send(cx, "what's wrong here?");
        trek.wait_done(cx, &id, RunState::Idle).await;
        trek.thread_view(cx).update(cx, |v, cx| v.scroll_to_top(cx));
        trek.render(cx);
        let ix = trek.item_ix(cx, &id, |i| matches!(i, Item::User { .. }));
        let width = |cx: &mut TestAppContext| {
            trek.bounds(cx, ("user-img", ix * 100))
                .expect("its tile")
                .size
                .width
        };
        assert_eq!(width(cx), px(120.), "a square until then");
        held::release(&wide);
        assert!(
            (0..400).any(|_| {
                std::thread::sleep(std::time::Duration::from_millis(10));
                width(cx) == px(192.)
            }),
            "{:?}",
            width(cx)
        );
    });
}

/// Somebody copies the file in by hand, or its disk comes late: long after the answer, when it's
/// no longer looked for by itself.
#[test]
fn a_missing_picture_is_looked_for_again_when_trek_or_the_thread_is_opened() {
    run(async |cx| {
        let trek = open(cx);
        answer(&trek, cx, "![One](one.png)\n\n![Two](two.png)").await;
        let id = trek.thread_id(cx);
        let missing = |cx: &mut TestAppContext, name: &str| {
            trek.bounds(cx, named("unshown-", name)).is_some()
        };
        assert!(missing(cx, "one.png") && missing(cx, "two.png"));
        for _ in 0..30 {
            cx.executor()
                .advance_clock(std::time::Duration::from_secs(30));
            cx.run_until_parked();
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        // From here on the clock stands still: nothing comes of a pause that ends.
        let lately = std::time::Duration::from_millis(2_100);
        std::thread::sleep(lately);
        let one = png(&trek, "one.png", 90, 60);
        assert!(missing(cx, "one.png"));
        gpui_kit::VisualTestContext::from_window(trek.window, cx).deactivate_window();
        trek.window(cx, |window, _| window.activate_window());
        assert!(
            comes(&trek, cx, &named("", one.display())),
            "Trek came to the front"
        );
        assert!(missing(cx, "two.png"));
        std::thread::sleep(lately);
        let two = png(&trek, "two.png", 90, 60);
        trek.update(cx, |ws, cx| ws.navigate(Route::Draft { project: None }, cx));
        trek.render(cx);
        trek.update(cx, |ws, cx| ws.navigate(Route::Thread(id), cx));
        assert!(
            comes(&trek, cx, &named("", two.display())),
            "the thread was opened"
        );
    });
}

/// Reading on below pictures whose size comes only now, or at the end of the thread: what's on
/// screen stays where it is, whatever the reader is doing.
#[test]
fn a_picture_that_comes_late_moves_nothing_that_is_being_read() {
    run(async |cx| {
        let trek = open(cx);
        // Strips of pictures: far less tall than the tiles that stand in for them.
        let names = [
            "still", "flick1", "flick2", "flick3", "flick4", "drag", "last",
        ];
        let strips = names.map(|name| png(&trek, &format!("{name}.png"), 400, 40));
        strips.iter().for_each(|p| held::hold(p));
        let [still, flicks @ .., drag, last] = &strips;
        let long = "It parses the flags, loads the settings and opens the window.\n\n".repeat(30);
        let text = format!(
            "{}{long}`src/marker.rs`\n\n{long}![](last.png)",
            names[..6]
                .iter()
                .map(|name| format!("![]({name}.png)\n\n"))
                .collect::<String>()
        );
        answer(&trek, cx, &text).await;
        let marker = |cx: &mut TestAppContext| {
            trek.bounds(cx, "path-src/marker.rs")
                .map(|b| b.top().as_f32())
        };
        let wheel = |cx: &mut TestAppContext, by: f32| {
            let wheel = gpui_kit::ScrollWheelEvent {
                position: point(px(640.), px(400.)),
                delta: gpui_kit::ScrollDelta::Pixels(point(px(0.), px(by))),
                ..Default::default()
            };
            trek.window(cx, |window, cx| {
                _ = window.dispatch_event(gpui_kit::InputEvent::to_platform_input(wheel), cx)
            });
            trek.render(cx);
        };
        // Up until the marker is on screen, and the pictures aren't.
        for _ in 0..200 {
            if marker(cx).is_some_and(|top| top > 200.) {
                break;
            }
            wheel(cx, 60.);
        }
        let at = marker(cx).expect("the marker came on screen");
        let list = cx.read(|cx| trek.root.read(cx).thread_view.read(cx).list(cx));
        let down = || list.logical_scroll_top().offset_in_item.as_f32();
        // Its size comes while the reader does `what`.
        let comes_during =
            |cx: &mut TestAppContext, path: &Path, what: &mut dyn FnMut(&mut TestAppContext)| {
                let before = trek_app::picture_size::news();
                held::release(path);
                for n in 0.. {
                    assert!(n < 400, "{path:?} never came");
                    what(cx);
                    std::thread::sleep(std::time::Duration::from_millis(10));
                    cx.run_until_parked();
                    if trek_app::picture_size::news() > before {
                        break;
                    }
                }
                what(cx);
                trek.render(cx);
            };
        // 280 points less above, and nothing on screen moves.
        let was = down();
        comes_during(cx, still, &mut |_| {});
        assert_eq!((marker(cx), down()), (Some(at), was - 280.));

        // A flick goes on, by as much as the fingers do. (Several, as the disk may answer at any
        // point of a frame.)
        let mut moved = 0.;
        for flick in flicks {
            comes_during(cx, flick, &mut |cx| {
                let by = if moved > 0. { -7. } else { 7. };
                wheel(cx, by);
                moved += by;
                assert_eq!(marker(cx), Some(at + moved));
            });
        }
        assert_eq!(down(), was - 5. * 280. - moved);
        let at = at + moved;

        // The scroll bar held where it is: all stays as it was until it's let go.
        let was = down();
        list.scrollbar_drag_started();
        let bar = list.scroll_px_offset_for_scrollbar();
        comes_during(cx, drag, &mut |cx| {
            list.set_offset_from_scrollbar(bar);
            trek.render(cx);
            assert_eq!(marker(cx), Some(at));
        });
        assert_eq!(down(), was);
        list.scrollbar_drag_ended();
        trek.render(cx);
        trek.render(cx);
        assert_eq!((marker(cx), down()), (Some(at), was - 280.));

        // At the end, it's the end that stays.
        trek.click(cx, "jump-to-latest");
        trek.render(cx);
        let foot = |cx: &mut TestAppContext, what: &str| {
            let picture = trek.bounds(cx, named(what, last.display()));
            picture.expect("the last picture").bottom()
        };
        let was = foot(cx, "waiting-");
        comes_during(cx, last, &mut |_| {});
        assert_eq!(foot(cx, ""), was);
        assert!(!trek.visible(cx, "jump-to-latest"));
    });
}

/// A file an answer names before it's written: its chip is muted, and comes alive when the turn
/// ends, when Trek comes to the front and when the thread is opened.
#[test]
fn a_path_named_before_its_file_is_written_is_looked_for_again() {
    run(async |cx| {
        let trek = open(cx);
        // However lately it was found missing.
        trek_app::system::lately::keep_for(std::time::Duration::from_secs(3600));
        answer(&trek, cx, "`out/one.txt`\n\n`out/two.txt`\n\n`out/six.txt`").await;
        let id = trek.thread_id(cx);
        let turn = |cx: &mut TestAppContext, state: RunState| {
            trek.update(cx, |ws, cx| {
                let thread = ws.threads.iter_mut().find(|t| t.id == id);
                thread.expect("the thread").run_state = state;
                cx.notify();
            });
        };
        turn(cx, RunState::Working);
        let wide = |cx: &mut TestAppContext, name: &str| {
            trek.render(cx);
            let chip = gpui_kit::SharedString::from(format!("path-out/{name}"));
            trek.bounds(cx, chip).expect("its chip").size.width
        };
        // Its file is written, which drawing alone doesn't notice. How wide its chip is muted.
        let write = |cx: &mut TestAppContext, name: &str| {
            let muted = wide(cx, name);
            std::fs::create_dir_all(trek.project.join("out")).unwrap();
            std::fs::write(trek.project.join("out").join(name), "words").unwrap();
            assert_eq!(wide(cx, name), muted);
            muted
        };
        // One that's there has room for the wash under the pointer: 2 points on either side.
        let rim = px(3.);

        let muted = write(cx, "one.txt");
        turn(cx, RunState::Idle);
        assert!(wide(cx, "one.txt") > muted + rim, "the turn ended");

        let muted = write(cx, "two.txt");
        gpui_kit::VisualTestContext::from_window(trek.window, cx).deactivate_window();
        trek.window(cx, |window, _| window.activate_window());
        assert!(wide(cx, "two.txt") > muted + rim, "Trek came to the front");

        let muted = write(cx, "six.txt");
        trek.update(cx, |ws, cx| ws.navigate(Route::Draft { project: None }, cx));
        trek.render(cx);
        trek.update(cx, |ws, cx| ws.navigate(Route::Thread(id.clone()), cx));
        assert!(wide(cx, "six.txt") > muted + rim, "the thread was opened");
    });
}

/// Files named on a disk that has gone away: the window waits for the first of them, briefly and
/// once, and draws again only when the disk says something else than it did.
#[test]
fn a_disk_that_does_not_answer_holds_nothing_up() {
    use trek_app::system::lately::held_up;
    use trek_app::test_support::take_renders;
    run(async |cx| {
        let trek = open(cx);
        let gone = ["a", "b", "c"].map(|name| format!("/trek-test/gone/disk/{name}.txt"));
        let hold = || gone.iter().for_each(|p| held::hold(Path::new(p)));
        let release = || gone.iter().for_each(|p| held::release(Path::new(p)));
        hold();
        let text = gone.each_ref().map(|p| format!("`{p}`\n\n")).concat();
        answer(&trek, cx, &text).await;
        let wide = |cx: &mut TestAppContext, path: &str| {
            let chip = gpui_kit::SharedString::from(format!("path-{path}"));
            trek.bounds(cx, chip).expect("its chip").size.width
        };
        let waiting = gone.each_ref().map(|p| wide(cx, p));
        (0..5).for_each(|_| trek.render(cx));
        // The first is being asked about, and each of the others is in line once.
        assert_eq!(held_up(Path::new(&gone[0])), (1, 2));

        // It answers: there are no such files, and the room kept for its wash goes.
        let settle = |cx: &mut TestAppContext| {
            for _ in 0..30 {
                std::thread::sleep(std::time::Duration::from_millis(10));
                cx.run_until_parked();
            }
        };
        release();
        settle(cx);
        for (path, waiting) in gone.iter().zip(waiting) {
            assert!(wide(cx, path) < waiting - px(3.), "{path}");
        }

        // Asked again, it says the same.
        hold();
        trek.render(cx);
        take_renders();
        release();
        settle(cx);
        assert_eq!(held_up(Path::new(&gone[0])), (1, 0));
        assert_eq!(take_renders().get("TrekWindow"), None);
    });
}
