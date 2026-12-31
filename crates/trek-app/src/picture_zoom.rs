//! How large a picture is drawn, and where: the maths of the image preview (`image_preview`) and
//! of the editor's image tabs (`ide::preview`). It fits its place, or is so many times its actual
//! pixels; zooming keeps the point under the fingers, the pointer or the middle where it is.

use crate::zoom::Step;
use gpui_kit::*;

/// The most times its actual pixels a picture is drawn (a tiny one: until it fills its place).
const MOST: f32 = 8.;
/// How much a key zooms.
const STEP: f32 = 1.25;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Zoom {
    /// As it fits its place, whatever size that is.
    #[default]
    Fit,
    /// So many times its actual pixels.
    Times(f32),
}

/// A picture's place on screen.
#[derive(Clone, Copy, Debug)]
pub struct Place {
    /// Where it's drawn and pans, in the window.
    pub area: Bounds<Pixels>,
    /// One image pixel to one screen pixel, in points.
    pub actual: Size<Pixels>,
    /// Its size at `Zoom::Fit`, drawn in the middle of the area (a long picture's is taller).
    pub fit: Size<Pixels>,
}

impl Place {
    fn fit_times(&self) -> f32 {
        self.fit.width / self.actual.width
    }

    fn most(&self) -> f32 {
        let fills = (self.area.size.width / self.actual.width)
            .min(self.area.size.height / self.actual.height);
        MOST.max(fills).max(2. * self.fit_times())
    }

    /// How many times its actual pixels it's drawn: never less than fits (its place may have
    /// grown since it was zoomed).
    pub fn times(&self, zoom: Zoom) -> f32 {
        match zoom {
            Zoom::Fit => self.fit_times(),
            Zoom::Times(times) => times.max(self.fit_times()),
        }
    }

    /// Whether it has more pixels than fit.
    pub fn has_more(&self) -> bool {
        self.fit.width < self.actual.width - px(0.5)
    }

    /// `times` its actual pixels, within the limits.
    fn limited(&self, times: f32) -> Zoom {
        if times <= self.fit_times() {
            Zoom::Fit
        } else {
            Zoom::Times(times.min(self.most()))
        }
    }

    /// `zoom` made `by` times larger, as a pinch or a wheel does.
    pub fn scaled(&self, zoom: Zoom, by: f32) -> Zoom {
        self.limited(self.times(zoom) * by.clamp(0.25, 4.))
    }

    /// Where a key goes from `zoom`: it stops at actual pixels on the way past them.
    pub fn stepped(&self, zoom: Zoom, step: Step) -> Zoom {
        let from = self.times(zoom);
        let to = match step {
            Step::Reset => return Zoom::Fit,
            Step::In => from * STEP,
            Step::Out => from / STEP,
        };
        let passes = (from < 0.95 && to > 1.) || (from > 1.05 && to < 1.);
        // Not a last step too small to see.
        if step == Step::Out && to < self.fit_times() * 1.05 {
            return Zoom::Fit;
        }
        self.limited(if passes { 1. } else { to })
    }

    fn size(&self, zoom: Zoom) -> Size<Pixels> {
        match zoom {
            Zoom::Fit => self.fit,
            zoom => {
                let times = self.times(zoom);
                size(self.actual.width * times, self.actual.height * times)
            }
        }
    }

    /// The scrolling area: the picture, or its place where it's narrower or shorter.
    pub fn content(&self, zoom: Zoom) -> Size<Pixels> {
        self.size(zoom).max(&self.area.size)
    }

    pub fn in_content(&self, zoom: Zoom) -> Bounds<Pixels> {
        let (image, c) = (self.size(zoom), self.content(zoom));
        Bounds::new(
            point((c.width - image.width) / 2., (c.height - image.height) / 2.),
            image,
        )
    }

    /// A pan offset kept on the picture.
    pub fn clamp(&self, zoom: Zoom, offset: Point<Pixels>) -> Point<Pixels> {
        clamp_offset(offset, self.content(zoom), self.area.size)
    }

    /// Where the picture is in the window, panned to `offset` where it's larger than its place.
    pub fn on_screen(&self, zoom: Zoom, offset: Point<Pixels>) -> Bounds<Pixels> {
        let image = self.in_content(zoom);
        Bounds::new(
            self.area.origin + self.clamp(zoom, offset) + image.origin,
            image.size,
        )
    }

    /// The pan offset at `to` that leaves what's at `at` in the window where it is, as far as the
    /// picture still covers its place.
    pub fn pan_for(
        &self,
        from: Zoom,
        offset: Point<Pixels>,
        to: Zoom,
        at: Point<Pixels>,
    ) -> Point<Pixels> {
        let was = self.on_screen(from, offset);
        let (fx, fy) = (
            (at.x - was.origin.x) / was.size.width,
            (at.y - was.origin.y) / was.size.height,
        );
        let image = self.in_content(to);
        let pan = point(
            at.x - self.area.origin.x - image.origin.x - image.size.width * fx,
            at.y - self.area.origin.y - image.origin.y - image.size.height * fy,
        );
        self.clamp(to, pan)
    }
}

/// Keep a pan offset on the image: offsets run from 0 (top left) down to minus the overhang.
pub fn clamp_offset(
    offset: Point<Pixels>,
    content: Size<Pixels>,
    area: Size<Pixels>,
) -> Point<Pixels> {
    let max_x = (content.width - area.width).max(px(0.));
    let max_y = (content.height - area.height).max(px(0.));
    point(
        offset.x.clamp(-max_x, px(0.)),
        offset.y.clamp(-max_y, px(0.)),
    )
}

/// How much larger a turn of the wheel makes a picture: Ctrl held on Windows and Linux (some
/// touchpads' pinch comes as that too). `None` for one that scrolls.
pub fn wheel(e: &ScrollWheelEvent, line: Pixels) -> Option<f32> {
    (!crate::keys::is_mac() && e.modifiers.control)
        .then(|| (e.delta.pixel_delta(line).y.as_f32() * 0.004).exp())
}

/// The zoom as the preview and the status bar write it; nothing while it fits.
pub fn percent(zoom: Zoom, place: Option<&Place>) -> Option<String> {
    let place = place.filter(|_| zoom != Zoom::Fit)?;
    Some(format!("{:.0}%", place.times(zoom) * 100.))
}

#[cfg(test)]
mod tests {
    use super::{Place, Zoom, clamp_offset};
    use crate::zoom::Step;
    use gpui_kit::{Bounds, Pixels, Point, point, px, size};

    /// A place 1000 × 700 with its corner at (0, 50), and a picture `w` × `h` points fitted to it.
    fn place(w: f32, h: f32) -> Place {
        let k = (1000. / w).min(700. / h).min(1.);
        Place {
            area: Bounds::new(point(px(0.), px(50.)), size(px(1000.), px(700.))),
            actual: size(px(w), px(h)),
            fit: size(px(w * k), px(h * k)),
        }
    }

    /// Which part of the picture (0 to 1 each way) is at `at`.
    fn under(p: &Place, zoom: Zoom, offset: Point<Pixels>, at: Point<Pixels>) -> (f32, f32) {
        let b = p.on_screen(zoom, offset);
        (
            (at.x - b.origin.x) / b.size.width,
            (at.y - b.origin.y) / b.size.height,
        )
    }

    fn near(a: (f32, f32), b: (f32, f32)) {
        assert!(
            (a.0 - b.0).abs() < 1e-3 && (a.1 - b.1).abs() < 1e-3,
            "{a:?} {b:?}"
        );
    }

    #[test]
    fn the_point_zoomed_at_stays_still() {
        // The place's own proportions, so it covers it at any zoom.
        let p = place(2000., 1400.);
        let at = point(px(730.), px(220.));
        let (mut zoom, mut offset) = (Zoom::Fit, Point::default());
        let was = under(&p, zoom, offset, at);
        for by in [1.02, 1.3, 1.9, 1.5, 0.8, 0.7] {
            let to = p.scaled(zoom, by);
            offset = p.pan_for(zoom, offset, to, at);
            zoom = to;
            near(under(&p, zoom, offset, at), was);
        }
        assert!(p.times(zoom) > 1., "past actual pixels: {zoom:?}");
        // All the way out it fits again, in the middle.
        let to = p.scaled(zoom, 0.25);
        assert_eq!(to, Zoom::Fit);
        assert_eq!(p.pan_for(zoom, offset, to, at), Point::default());
    }

    #[test]
    fn leaving_and_reaching_fit_moves_nothing() {
        for (w, h) in [(2000., 1400.), (3000., 500.), (400., 300.), (900., 9000.)] {
            let p = place(w, h);
            let fit = p.on_screen(Zoom::Fit, Point::default());
            let to = p.scaled(Zoom::Fit, 1.0001);
            assert_ne!(to, Zoom::Fit);
            let at = point(px(300.), px(200.));
            let now = p.on_screen(to, p.pan_for(Zoom::Fit, Point::default(), to, at));
            for (a, b) in [
                (fit.origin.x, now.origin.x),
                (fit.origin.y, now.origin.y),
                (fit.right(), now.right()),
                (fit.bottom(), now.bottom()),
            ] {
                assert!((a - b).abs() < px(1.), "{w} × {h}: {fit:?} {now:?}");
            }
        }
    }

    #[test]
    fn never_smaller_than_fit_nor_past_the_most() {
        let p = place(2000., 1400.);
        assert_eq!(p.scaled(Zoom::Fit, 0.5), Zoom::Fit);
        assert_eq!(p.scaled(Zoom::Times(7.), 3.), Zoom::Times(8.));
        assert_eq!(p.stepped(Zoom::Times(8.), Step::In), Zoom::Times(8.));
        // Its place grew since: it's as large as fits, and no pan leaves it.
        assert_eq!(p.times(Zoom::Times(0.1)), 0.5);
        let far = p.on_screen(Zoom::Times(2.), point(px(9e5), px(-9e5)));
        assert_eq!((far.left(), far.bottom()), (px(0.), px(750.)));
    }

    #[test]
    fn small_pictures_zoom_too() {
        let p = place(16., 16.);
        assert_eq!(p.times(Zoom::Fit), 1.);
        assert_eq!(p.stepped(Zoom::Fit, Step::In), Zoom::Times(1.25));
        // Until it fills its place, in the middle all the way.
        let most = p.scaled(Zoom::Times(40.), 4.);
        assert_eq!(p.on_screen(most, Point::default()).size.height, px(700.));
        assert_eq!(p.on_screen(most, Point::default()).center().x, px(500.));
    }

    #[test]
    fn a_long_picture_zooms_where_it_is_read() {
        // As wide as its place, and read some way down.
        let p = Place {
            fit: size(px(1000.), px(9000.)),
            ..place(1500., 13500.)
        };
        let offset = point(px(0.), px(-4000.));
        let at = point(px(200.), px(300.));
        let was = under(&p, Zoom::Fit, offset, at);
        let to = p.stepped(Zoom::Fit, Step::In);
        let pan = p.pan_for(Zoom::Fit, offset, to, at);
        near(under(&p, to, pan, at), was);
        // And back.
        let back = p.pan_for(to, pan, Zoom::Fit, at);
        assert!((back.y - offset.y).abs() < px(0.1) && back.x == px(0.));
    }

    #[test]
    fn keys_stop_at_actual_pixels_and_at_fit() {
        let p = place(2000., 1400.);
        let (mut zoom, mut seen) = (Zoom::Fit, vec![]);
        for _ in 0..5 {
            zoom = p.stepped(zoom, Step::In);
            seen.push(p.times(zoom));
        }
        assert_eq!(seen, [0.625, 0.78125, 0.9765625, 1.2207031, 1.5258789]);
        assert_eq!(p.stepped(Zoom::Times(0.9), Step::In), Zoom::Times(1.));
        assert_eq!(p.stepped(Zoom::Times(1.2), Step::Out), Zoom::Times(1.));
        assert_eq!(p.stepped(Zoom::Times(0.64), Step::Out), Zoom::Fit);
        assert_eq!(p.stepped(Zoom::Times(5.), Step::Reset), Zoom::Fit);
    }

    #[test]
    fn panning_stays_on_the_image() {
        let content = size(px(2000.), px(1000.));
        let area = size(px(1000.), px(800.));
        assert_eq!(
            clamp_offset(point(px(50.), px(-500.)), content, area),
            point(px(0.), px(-200.))
        );
        assert_eq!(
            clamp_offset(point(px(-1500.), px(0.)), content, area),
            point(px(-1000.), px(0.))
        );
    }
}
