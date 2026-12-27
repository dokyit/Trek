#![cfg(target_os = "macos")]
//! What moves by itself (`Window::paint_live`) on a Mac's GPU: a frame drawn from the picture kept of
//! what stands still and the pieces that moved is the frame drawn whole, pixel for pixel. Drawn by
//! the app's own Metal renderer into a texture; no window is opened.

mod common;

use gpui_kit::{
    AnyWindowHandle, AppContext as _, Bounds, BoxShadow, ContentMask, Context, DevicePixels,
    HeadlessAppContext, Hsla, IntoElement, ParentElement as _, PathBuilder, Pixels,
    PlatformHeadlessRenderer as _, Quad, Render, ScaledPixels, Scene, ScenePatches, Styled as _,
    Transformation, Window, canvas, div, fill, linear_color_stop, linear_gradient, point, px,
    radians, rgb, rgba, size, svg,
};
use image::RgbaImage;
use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

const EVERY: Duration = Duration::from_millis(50);
const SPOKE: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="M12 2v9M3 12h5" stroke="black" stroke-width="3"/></svg>"#;

/// Everything a scene can hold, still and moving, over and under one another.
struct Everything {
    at: Rc<Cell<f32>>,
    /// Something that isn't live, which a view has to draw for.
    note: usize,
    /// A path filled with a gradient, under the square that moves.
    slope: bool,
}

fn arc(window: &mut Window, center: gpui_kit::Point<Pixels>, r: f32, from: f32, color: Hsla) {
    let mut path = PathBuilder::stroke(px(2.));
    for i in 0..=24 {
        let a = from + i as f32 / 24. * 4.;
        let p = point(center.x + px(r * a.cos()), center.y + px(r * a.sin()));
        if i == 0 {
            path.move_to(p)
        } else {
            path.line_to(p)
        }
    }
    window.paint_path(path.build().expect("path"), color);
}

/// Two see-through paths over one another, in one layer.
fn spinner(turn: Rc<Cell<f32>>, x: f32, y: f32) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |b: Bounds<Pixels>, _, window, cx| {
            window.paint_live(b, EVERY, cx, move |b, window, _| {
                arc(window, b.center(), 8., 0., rgba(0xffffff26).into());
                let from = turn.get() / 7.;
                arc(window, b.center(), 8., from, rgba(0xffffffbf).into());
            });
        },
    )
    .absolute()
    .left(px(x))
    .top(px(y))
    .size(px(20.))
}

impl Render for Everything {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let (square, turn, ring) = (self.at.clone(), self.at.clone(), self.at.clone());
        let shadow = BoxShadow {
            color: rgba(0x00000088).into(),
            offset: point(px(3.), px(5.)),
            blur_radius: px(9.),
            spread_radius: px(1.),
            inset: false,
        };
        div()
            .size_full()
            .bg(linear_gradient(
                30.,
                linear_color_stop(rgb(0x204060), 0.),
                linear_color_stop(rgb(0xc08040), 1.),
            ))
            .child(
                div()
                    .absolute()
                    .left(px(20.3))
                    .top(px(15.7))
                    .w(px(180.))
                    .h(px(70.))
                    .rounded(px(12.))
                    .border_2()
                    .border_color(rgba(0xffffff99))
                    .bg(rgba(0x10203080))
                    .shadow(vec![shadow])
                    .text_color(rgb(0xffffff))
                    .child(format!("Working on it, note {}", self.note)),
            )
            .children(self.slope.then(|| {
                canvas(
                    |_, _, _| {},
                    |b: Bounds<Pixels>, _, window, _| {
                        let mut path = PathBuilder::fill();
                        path.move_to(b.bottom_left());
                        path.line_to(b.top_right());
                        path.line_to(b.bottom_right());
                        path.close();
                        let fades = linear_gradient(
                            0.,
                            linear_color_stop(rgb(0xff0000), 0.),
                            linear_color_stop(rgb(0x0000ff), 1.),
                        );
                        window.paint_path(path.build().expect("path"), fades);
                    },
                )
                .absolute()
                .left(px(10.))
                .top(px(10.))
                .w(px(200.))
                .h(px(120.))
            }))
            // A square that moves over the card and its words, and under a pane you see through.
            .child(
                canvas(
                    |_, _, _| {},
                    move |b: Bounds<Pixels>, _, window, cx| {
                        window.paint_live(b, EVERY, cx, move |b, window, _| {
                            let x = b.left() + px(square.get());
                            window.paint_quad(
                                fill(
                                    Bounds::new(point(x, b.top()), size(px(21.5), px(17.))),
                                    rgba(0x22dd66bb),
                                )
                                .corner_radii(px(5.)),
                            )
                        });
                        // A still path in the same place, as a ring around a spinner is.
                        arc(window, b.center(), 11., 0., rgba(0xffffff66).into());
                    },
                )
                .absolute()
                .left(px(10.))
                .top(px(24.))
                .w(px(220.))
                .h(px(20.)),
            )
            .child(
                div()
                    .absolute()
                    .left(px(60.))
                    .top(px(10.))
                    .size(px(40.))
                    .bg(rgba(0xff00ff44)),
            )
            // An icon that turns, and a path that does.
            .child(
                svg()
                    .data(SPOKE)
                    .absolute()
                    .left(px(230.5))
                    .top(px(110.25))
                    .size(px(24.))
                    .text_color(rgb(0xffee00))
                    .with_live_transformation(EVERY, move || {
                        Transformation::rotate(radians(turn.get() / 9.))
                    }),
            )
            // Partly out of the window: a piece ends where the window does.
            .child(spinner(ring.clone(), 286., 140.))
            // Over the card, its words and a pane: at another depth, things between the two.
            .child(
                div()
                    .absolute()
                    .left(px(140.))
                    .top(px(50.))
                    .size(px(50.))
                    .bg(rgba(0x40a0ff55))
                    .child(div().size_full().bg(rgba(0x00000033)).child("ok")),
            )
            .child(spinner(ring.clone(), 145., 52.))
            .child(spinner(ring, 158., 58.))
    }
}

/// Two rings and next to nothing else, on two depths: one on the window, one on a box.
struct Rings {
    at: Rc<Cell<f32>>,
    /// Words on the window come between the rings, and are in no ring's piece. Without them the two
    /// are drawn in one go, though the one on the box stands still and is in no piece either.
    words: bool,
}

impl Render for Rings {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let window = div().size_full().bg(rgb(0x204060));
        let window = window.child(spinner(self.at.clone(), 20., 20.)).child(
            div()
                .absolute()
                .left(px(100.))
                .top(px(100.))
                .size(px(60.))
                .bg(rgb(0x802040)),
        );
        if self.words {
            let words = div()
                .absolute()
                .left(px(200.))
                .top(px(20.))
                .child("Working");
            window.child(words.text_color(rgb(0xffffff))).child(spinner(
                self.at.clone(),
                120.,
                120.,
            ))
        } else {
            window.child(
                canvas(
                    |_, _, _| {},
                    |b: Bounds<Pixels>, _, window, _| {
                        arc(window, b.center(), 8., 0., rgba(0xffffff80).into())
                    },
                )
                .absolute()
                .left(px(120.))
                .top(px(120.))
                .size(px(20.)),
            )
        }
    }
}

/// Two see-through rings over one another in one layer, standing still, partly under what moves.
struct Around {
    at: Rc<Cell<f32>>,
    /// A square moves, with two more rings over it: what's left when it's taken out are paths with
    /// nothing between them. Otherwise a ring moves, drawn in one go with the two under it.
    square: bool,
}

fn still_rings(x: f32) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        |b: Bounds<Pixels>, _, window, _| {
            window.paint_layer(b, |window| {
                arc(window, b.center(), 20., 0., rgba(0xffffff80).into());
                arc(window, b.center(), 20., 1., rgba(0xffffff80).into());
            })
        },
    )
    .absolute()
    .left(px(x))
    .top(px(x))
    .size(px(48.))
}

impl Render for Around {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let window = div().size_full().bg(rgb(0x204060)).child(still_rings(20.));
        if !self.square {
            return window.child(spinner(self.at.clone(), 56., 56.));
        }
        let at = self.at.clone();
        let square = canvas(
            |_, _, _| {},
            move |b: Bounds<Pixels>, _, window, cx| {
                let at = at.clone();
                window.paint_live(b, EVERY, cx, move |b, window, _| {
                    let by = point(px(at.get() % 10.), px(0.));
                    let square = Bounds::new(b.origin + by, size(px(8.), px(8.)));
                    window.paint_quad(fill(square, rgb(0xd07030)));
                });
            },
        );
        window
            .child(square.absolute().left(px(56.)).top(px(56.)).size(px(20.)))
            .child(still_rings(64.))
    }
}

/// Narrow bands from top to bottom, each moving by itself: next to nothing of the window, but
/// more than a texture's length one under the other.
struct Bands(Rc<Cell<f32>>);

impl Render for Bands {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let band = |i: usize| {
            let at = self.0.clone();
            canvas(
                |_, _, _| {},
                move |b: Bounds<Pixels>, _, window, cx| {
                    let at = at.clone();
                    window.paint_live(b, EVERY, cx, move |b, window, _| {
                        let color = gpui_kit::hsla(at.get() / 40., 0.6, 0.5, 1.);
                        window.paint_quad(fill(b, color));
                    });
                },
            )
            .absolute()
            .left(px(3. * i as f32))
            .top(px(0.))
            .w(px(1.))
            .h(px(200.))
        };
        div()
            .size_full()
            .bg(rgb(0x204060))
            .children((0..90).map(band))
    }
}

fn show<V: Render>(
    view: impl FnOnce(Rc<Cell<f32>>) -> V,
) -> (
    HeadlessAppContext,
    AnyWindowHandle,
    gpui_kit::Entity<V>,
    Rc<Cell<f32>>,
) {
    let mut cx = HeadlessAppContext::with_platform(common::text_system(), Arc::new(()), || {
        Ok(Some(Box::new(
            gpui_macos::metal_renderer::MetalHeadlessRenderer::new(),
        )))
    });
    let at = Rc::new(Cell::new(3.));
    let view = view(at.clone());
    let window = cx
        .open_window(size(px(300.), px(200.)), |_, cx| cx.new(|_| view))
        .expect("window");
    let view = cx
        .update_window(window.into(), |view, _, _| view)
        .expect("window")
        .downcast::<V>()
        .expect("view");
    cx.run_until_parked();
    (cx, window.into(), view, at)
}

fn everything(at: Rc<Cell<f32>>) -> Everything {
    Everything {
        at,
        note: 0,
        slope: false,
    }
}

/// The window's next frame, if only what moves by itself is due.
fn live_frame(cx: &mut HeadlessAppContext, window: AnyWindowHandle) -> bool {
    cx.advance_clock(EVERY);
    cx.run_until_parked();
    cx.update_window(window, |_, window, cx| window.draw_live_if_due(cx))
        .expect("window")
}

/// Pixels that may differ: a path moved with its piece is moved by whole pixels, but where its edge
/// goes right through one of a pixel's four samples, it can round to its other side.
const TIES: usize = 2;

/// The frame on show looks the same from its pieces and whole. Whether it was drawn from pieces.
#[track_caller]
fn same(cx: &mut HeadlessAppContext, window: AnyWindowHandle, what: &str) -> bool {
    let (off, patched) = differs(cx, window);
    assert!(off <= TIES, "{what}: {off} pixels differ");
    patched
}

/// How many pixels differ by more than the rounding of one blend, and whether it was drawn from
/// pieces.
fn differs(cx: &mut HeadlessAppContext, window: AnyWindowHandle) -> (usize, bool) {
    cx.update_window(window, |_, window, _| {
        let (presented, patched) = window.render_presented_to_image().expect("presented");
        let whole = window.render_to_image().expect("whole");
        (pixels_off(&presented, &whole), patched)
    })
    .expect("window")
}

fn pixels_off(presented: &RgbaImage, whole: &RgbaImage) -> usize {
    assert_eq!(presented.dimensions(), whole.dimensions());
    presented
        .enumerate_pixels()
        .zip(whole.pixels())
        .filter(|((x, y, a), b)| {
            let off = a.0.iter().zip(b.0).any(|(a, b)| a.abs_diff(b) > 1);
            if off {
                eprintln!("at {x},{y}: {:?} from pieces, {:?} whole", a.0, b.0);
            }
            off
        })
        .count()
}

#[test]
fn a_frame_drawn_from_pieces_is_the_frame_drawn_whole() {
    let (mut cx, window, view, at) = show(everything);
    assert!(
        !same(&mut cx, window, "first"),
        "a frame a view drew is drawn whole"
    );
    let first = cx.capture_screenshot(window).expect("shot");
    for step in 1..40 {
        at.set(step as f32 * 4.7);
        assert!(live_frame(&mut cx, window));
        let step = format!("step {step}");
        assert!(same(&mut cx, window, &step), "{step} is drawn whole");
    }
    let last = cx.capture_screenshot(window).expect("shot");
    assert_ne!(first, last, "nothing moved");
    // A view changes: a new picture is kept, with the change in it.
    for note in 1..4 {
        view.update(&mut cx, |v, cx| {
            v.note = note;
            cx.notify();
        });
        cx.run_until_parked();
        same(&mut cx, window, "changed");
        at.set(60. + note as f32 * 9.);
        assert!(live_frame(&mut cx, window));
        assert!(same(&mut cx, window, "changed, moving"), "drawn whole");
    }
}

#[test]
fn a_gradient_no_piece_can_hold_has_the_window_drawn_whole() {
    let (mut cx, window, view, at) = show(everything);
    view.update(&mut cx, |v, cx| {
        v.slope = true;
        cx.notify();
    });
    cx.run_until_parked();
    for step in 1..5 {
        at.set(step as f32 * 21.);
        assert!(live_frame(&mut cx, window));
        assert!(!same(&mut cx, window, "slope"), "drawn from pieces");
    }
}

/// Paths over one another in one layer look other when they're drawn by themselves than along with
/// paths of another depth: a piece has them drawn as the window does.
#[test]
fn rings_blend_in_a_piece_as_they_do_in_the_window() {
    for words in [true, false] {
        let (mut cx, window, _, at) = show(|at| Rings { at, words });
        for step in 1..8 {
            at.set(step as f32 * 3.1);
            assert!(live_frame(&mut cx, window));
            let step = format!("words {words}, step {step}");
            assert!(same(&mut cx, window, &step), "{step} is drawn whole");
        }
    }
}

/// What stands still beside something that moves looks as it does in a frame a view draws, though
/// the picture kept of it hasn't what moves in it.
#[test]
fn still_rings_look_the_same_when_what_moves_is_taken_out() {
    for square in [true, false] {
        let (mut cx, window, view, at) = show(|at| Around { at, square });
        for step in 1..5 {
            at.set(step as f32 * 3.1);
            assert!(live_frame(&mut cx, window));
            let step = format!("square {square}, step {step}");
            assert!(same(&mut cx, window, &step), "{step} is drawn whole");
            let presented = |cx: &mut HeadlessAppContext| {
                cx.update_window(window, |_, window, _| window.render_presented_to_image())
                    .expect("window")
                    .expect("presented")
            };
            let (moved, _) = presented(&mut cx);
            view.update(&mut cx, |_, cx| cx.notify());
            cx.run_until_parked();
            let (drawn, patched) = presented(&mut cx);
            assert!(!patched, "a frame a view drew is drawn whole");
            let off = pixels_off(&moved, &drawn);
            assert!(off <= TIES, "{step}: {off} pixels differ from a view's");
        }
    }
}

#[test]
fn pieces_longer_than_a_texture_have_the_window_drawn_whole() {
    let (mut cx, window, _, at) = show(Bands);
    for step in 1..3 {
        at.set(step as f32 * 7.);
        assert!(live_frame(&mut cx, window));
        assert!(!same(&mut cx, window, "bands"), "drawn from pieces");
    }
}

/// The picture kept is drawn once, and the GPU can give up on it after that frame has gone out.
#[test]
fn a_picture_the_gpu_gave_up_on_is_drawn_again() {
    let filled = |color: u32| {
        let whole = Bounds::new(
            point(ScaledPixels::from(0.), ScaledPixels::from(0.)),
            size(ScaledPixels::from(64.), ScaledPixels::from(64.)),
        );
        let mut scene = Scene::default();
        scene.insert_primitive(Quad {
            bounds: whole,
            content_mask: ContentMask { bounds: whole },
            background: rgb(color).into(),
            ..Default::default()
        });
        scene.finish();
        scene
    };
    let (red, blue) = (filled(0xff0000), filled(0x0000ff));
    let mut renderer = gpui_macos::metal_renderer::MetalHeadlessRenderer::new();
    let mut shown = |still: &Scene, fail: bool| {
        if fail {
            renderer.fail_kept_picture();
        }
        let size = size(DevicePixels(64), DevicePixels(64));
        let image = renderer.render_patched_to_image(still, 1, &ScenePatches::default(), size);
        image.expect("image").get_pixel(32, 32).0
    };
    let first = shown(&red, false);
    // By its number it's the same picture, so what's kept is shown.
    assert_eq!(shown(&blue, false), first, "drawn again for nothing");
    let again = shown(&blue, true);
    assert_ne!(again, first, "the picture that failed is still shown");
    assert_eq!(shown(&red, false), again, "the new picture isn't kept");
}
