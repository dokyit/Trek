//! The board, painted: its frames' pictures, a hairline round each, and their names.
//!
//! Everything here runs for each frame of a pan, so nothing is laid out and nothing off the pane
//! is looked at twice.

use super::pics::UPLOAD_PER_FRAME;
use super::{Area, DesignsView};
use crate::scale::text;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::*;
use trek_core::designs::walk::Dir;
use trek_core::designs::{Frame, Kind, ROW_GAP};
use trek_i18n::t;

/// From a frame's top edge up to the top of its label, in points on screen.
pub const LABEL_ROOM: f32 = 24.;
pub(super) const LABEL_LINE: f32 = 14.;
pub(super) const LABEL_TEXT: f32 = text::META;
const LABEL_GAP: f32 = 6.;
/// Between a frame's name and what follows it.
pub(super) const AFTER_NAME: f32 = 8.;
/// A label whose frame is cut by the pane's left edge stays this far from it.
pub(super) const STICK: f32 = 14.;
/// Frames narrower than this on screen go without a label, but for the picked ones.
const LABELLED: f32 = 34.;

pub fn kind_name(kind: &Kind) -> String {
    match kind {
        Kind::Web => t!("designs-kind-web"),
        Kind::Tablet => t!("designs-kind-tablet"),
        Kind::Phone => t!("designs-kind-phone"),
        Kind::Part => t!("designs-kind-part"),
        Kind::Picture | Kind::Other(_) => t!("designs-kind-picture"),
    }
}

/// The ground's dots: how far apart on the board, and never closer than this on screen.
const DOTS: f32 = 24.;
const DOT_WIDE: f32 = 1.75; // scale: ok, a dot's width
/// From a group's name to the label under it.
const OVER_LABEL: f32 = 8.;
const GROUP_LINE: f32 = 16.;
/// A page's corners as they'd be at its own size, and a phone's; and the least they are.
const ROUND: f32 = 9.;
const ROUND_PHONE: f32 = 46.;
const ROUND_LEAST: f32 = 2.;

/// From a frame to its size under it.
const UNDER: f32 = 8.;
const DOT: f32 = 6.;
const RING: f32 = 10.;
const AFTER_DOT: f32 = 5.;
const AFTER_RING: f32 = 6.;

/// What a picked frame is, and how large.
pub(super) fn size_words(f: &Frame, view: &DesignsView) -> SharedString {
    let size = size_only(f, view);
    match size.starts_with(|c: char| c.is_ascii_digit()) {
        true => format!("{} · {size}", kind_name(&f.kind)).into(),
        false => size,
    }
}

/// How large it is, or why that's not to be said.
fn size_only(f: &Frame, view: &DesignsView) -> SharedString {
    let broken = view.pics.held.get(&f.id).is_some_and(|h| h.broken);
    match broken {
        _ if super::work::is_waiting(&f.id) => t!("designs-still-to-come").into(),
        true => t!("designs-unreadable").into(),
        false => format!("{} × {}", f.w.round(), f.h.round()).into(),
    }
}

/// How wide `status` is after a name, its word and its dot or ring.
pub(super) fn status_wide(status: &super::work::Status, font: &Font, window: &Window) -> Pixels {
    let mark = match status {
        super::work::Status::Works(..) => RING + AFTER_RING,
        _ => DOT + AFTER_DOT,
    };
    super::label::wide(&status.words(), font, window) + px(mark + 8.)
}

fn arrow(dir: Dir) -> &'static str {
    match dir {
        Dir::Left => "←\u{2002}",
        Dir::Right => "→\u{2002}",
        Dir::Up => "↑\u{2002}",
        Dir::Down => "↓\u{2002}",
    }
}

/// The board's ground, and the window's round it: a step off Trek's own surface, so a white page
/// stands clear of it.
pub fn ground(cx: &App) -> Hsla {
    let theme = cx.theme();
    if theme.mode.is_dark() {
        theme.background.blend(theme.foreground.opacity(0.025))
    } else {
        // A little towards the accent: plain grey looks like dust beside Trek's own cool white.
        (theme.background)
            .blend(theme.foreground.opacity(0.0125))
            .blend(crate::palette::working(cx).opacity(0.0234))
    }
}

/// The corners of `f` on screen, at the zoom `z`.
pub(super) fn corners(f: &Frame, z: f32) -> Pixels {
    let round = match f.kind {
        Kind::Phone => ROUND_PHONE,
        _ => ROUND,
    };
    px((round * z).max(ROUND_LEAST))
}

/// A page nothing is on yet: paper in the light, and in the dark as far above Trek's own surface
/// as the board's ground is below it.
pub(super) fn blank_paper(cx: &App) -> Hsla {
    let mut paper = cx.theme().background;
    if cx.theme().mode.is_dark() {
        paper.l *= 1.45;
    }
    paper
}

/// What the labels are drawn with.
struct Inks {
    name: Hsla,
    picked: Hsla,
    faint: Hsla,
    line: Hsla,
    ink: Hsla,
    ember: Hsla,
    ember_text: Hsla,
    new: Hsla,
    paper: Hsla,
    font: Font,
    motion: bool,
}

impl DesignsView {
    pub(super) fn paint(
        &mut self,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.let_go(cx);
        let moving = self.tick();
        let theme = cx.theme();
        let inks = Inks {
            name: theme.muted_foreground,
            picked: crate::palette::working(cx),
            faint: theme.muted_foreground.opacity(0.85),
            line: (theme.foreground).opacity(if theme.mode.is_dark() { 0.09 } else { 0.07 }),
            ink: theme.foreground,
            ember: crate::palette::needs_you(cx),
            ember_text: crate::palette::needs_you_text(cx),
            new: crate::palette::emerald(cx),
            paper: blank_paper(cx),
            font: window.text_style().font(),
            motion: crate::motion::enabled(cx),
        };
        let held = (self.choosing.as_ref())
            .filter(|c| c.holding)
            .and_then(|_| self.as_it_is());
        let ground = ground(cx);
        let dots = (theme.foreground).opacity(if theme.mode.is_dark() { 0.07 } else { 0.09 });
        let mut sent = 0;
        let mut names = vec![];
        let mut waits = false;
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            let seen = self.cam.sees(self.room);
            let room = LABEL_ROOM / self.cam.z;
            // Its label is part of a frame, and reaches past a narrow one's right edge.
            let on_screen = |f: &&Frame| {
                f.x < seen.x + seen.w
                    && f.y - room < seen.y + seen.h
                    && f.y + f.h > seen.y
                    && f.x + f.w > seen.x
            };
            let alone = self
                .at()
                .filter(|_| self.open.is_some() || self.fading.is_some());
            let alone = alone.map(|f| f.id.as_str());
            // With one frame open the others are gone, and fade as it opens and closes.
            let gone = match (self.open.is_some(), self.fading) {
                (open, Some(at)) => {
                    let k = super::part_of_glide(at.elapsed()).min(1.);
                    if open { k } else { 1. - k }
                }
                (open, None) => f32::from(u8::from(open)),
            };
            if gone < 1. {
                if self.choosing.is_none() && !self.is_blank() {
                    self.dots(bounds, dots, window);
                }
                for f in (self.frames().iter())
                    .filter(on_screen)
                    .filter(|f| alone != Some(f.id.as_str()))
                {
                    // The page as it is, for as long as O is held.
                    let f = match &held {
                        Some(was) if self.picked.contains(&f.id) => was,
                        _ => f,
                    };
                    if super::work::is_waiting(&f.id) {
                        let sheet = fill(self.on_screen(Area::of(f), bounds), inks.paper);
                        window.paint_quad(sheet.corner_radii(self.round(f)));
                    }
                    waits |= self.paint_frame(f, bounds, &mut sent, window);
                    self.edge(f, bounds, &inks, window);
                    self.label(f, bounds, &inks, window, cx);
                }
                names = self.names_of_groups(bounds, &inks, window, cx);
                if gone > 0. {
                    window.paint_quad(fill(bounds, ground.opacity(gone)));
                }
            }
            if let Some(f) = alone.and_then(|id| self.frame(id)) {
                waits |= self.paint_frame(f, bounds, &mut sent, window);
                self.edge(f, bounds, &inks, window);
                self.label(f, bounds, &inks, window, cx);
                self.paint_parts(bounds, window, cx);
            }
        });
        self.group_names = names;
        self.place_live(bounds, window, cx);
        if moving || waits {
            window.request_animation_frame();
        }
    }

    /// The dots of the ground: they're the board's, and move with it. Zoomed, they part, and half
    /// of them go before they'd be a grey.
    fn dots(&self, bounds: Bounds<Pixels>, color: Hsla, window: &mut Window) {
        let mut apart = DOTS;
        while apart * self.cam.z < DOTS {
            apart *= 2.;
        }
        while apart * self.cam.z >= DOTS * 2. {
            apart /= 2.;
        }
        let from = |at: f32| (at / apart).floor() * apart - at;
        let (w, h) = (self.room.0 / self.cam.z, self.room.1 / self.cam.z);
        let place = |v: f32| px((v * self.cam.z * self.scale).round() / self.scale);
        let mut y = from(self.cam.y);
        while y < h + apart {
            let mut x = from(self.cam.x);
            while x < w + apart {
                let dot = Bounds {
                    origin: bounds.origin + point(place(x), place(y)),
                    size: size(px(DOT_WIDE), px(DOT_WIDE)),
                };
                // scale: ok, half its width: it's round
                window.paint_quad(fill(dot, color).corner_radii(px(DOT_WIDE / 2.)));
                x += apart;
            }
            y += apart;
        }
    }

    /// The corners of `f` as it's drawn now. An open page runs in a view that has none.
    fn round(&self, f: &Frame) -> Pixels {
        match self.open.is_some() {
            true => px(ROUND_LEAST),
            false => corners(f, self.cam.z),
        }
    }

    /// Each group's name, over the label of its first page: where each is.
    fn names_of_groups(
        &self,
        bounds: Bounds<Pixels>,
        inks: &Inks,
        window: &mut Window,
        cx: &mut App,
    ) -> Vec<(String, Bounds<Pixels>)> {
        let mut names = vec![];
        if self.open.is_some() || self.choosing.is_some() {
            return names;
        }
        let mut font = inks.font.clone();
        font.weight = FontWeight::SEMIBOLD;
        for group in trek_core::designs::groups(self.frames()) {
            let first = group.frames.first().and_then(|id| self.frame(id));
            let Some((name, first)) = group.name.zip(first) else {
                continue;
            };
            let at = self.on_screen(Area::of(first), bounds);
            let top = at.top() - px(self.label_gap() + LABEL_LINE + OVER_LABEL + GROUP_LINE);
            let left = at.left().max(bounds.left() + px(STICK));
            if at.right() < left + px(STICK) || top > bounds.bottom() || at.bottom() < bounds.top()
            {
                continue;
            }
            // It runs on past a narrow page, but not off the pane.
            let most = bounds.right() - left;
            let words = name.clone().into();
            let Some(line) = cut_at(text::BODY, &words, &font, inks.ink, most, window) else {
                continue;
            };
            let spot = Bounds {
                origin: point(left, top),
                size: size(line.width(), px(GROUP_LINE)),
            };
            // Far out there may be no room for it under the pages above, or beside another name.
            let held = |f: &Frame| {
                f.id != first.id && self.on_screen(Area::of(f), bounds).intersects(&spot)
            };
            if self.frames().iter().any(held) || names.iter().any(|(_, n)| n.intersects(&spot)) {
                continue;
            }
            names.push((name, spot));
            let _ = line.paint(
                spot.origin,
                px(GROUP_LINE),
                TextAlign::Left,
                None,
                window,
                cx,
            );
        }
        names
    }

    /// Between a frame and its label. Far out, where rows are closer than a label is tall, the
    /// picked one's keeps between them.
    pub(super) fn label_gap(&self) -> f32 {
        (LABEL_GAP.min((ROW_GAP * self.cam.z - LABEL_LINE) / 2.)).max(1.)
    }

    /// A frame's place on screen, on whole pixels: a copy made at just this size is drawn pixel
    /// for pixel, and two bands of it meet without a seam.
    pub(super) fn on_screen(&self, a: Area, bounds: Bounds<Pixels>) -> Bounds<Pixels> {
        let whole = |v: f32| (v * self.scale).round() / self.scale;
        let x = whole(bounds.origin.x.as_f32() + (a.x - self.cam.x) * self.cam.z);
        let y = whole(bounds.origin.y.as_f32() + (a.y - self.cam.y) * self.cam.z);
        Bounds {
            origin: point(px(x), px(y)),
            size: size(px(whole(a.w * self.cam.z)), px(whole(a.h * self.cam.z))),
        }
    }

    /// The frame's picture, from the best copy there is. True when a band of the sharp one waits
    /// for the next frame, as enough was handed to the graphics card in this one.
    fn paint_frame(
        &self,
        f: &Frame,
        bounds: Bounds<Pixels>,
        sent: &mut usize,
        window: &mut Window,
    ) -> bool {
        let at = self.on_screen(Area::of(f), bounds);
        let Some(held) = self.pics.held.get(&f.id) else {
            return false;
        };
        let mut send = |piece: &super::pics::Piece| {
            if !piece.sent.get() {
                if *sent > 0 && *sent + piece.bytes > UPLOAD_PER_FRAME {
                    return false;
                }
                *sent += piece.bytes;
                piece.sent.set(true);
            }
            true
        };
        // Far out the small copy is the better one: a large one drawn tiny shimmers.
        let wide = at.size.width.as_f32() * self.scale;
        let small_wide = held.small.as_ref().map_or(0, |s| s.image.size(0).width.0);
        let sharp = (held.sharp.as_ref()).filter(|_| wide > small_wide as f32);
        let round = self.round(f);
        // The bands in view, and whether they cover all of the frame that is.
        let mut bands = vec![];
        let (mut whole, mut waits) = (sharp.is_some(), false);
        if let Some(sharp) = sharp {
            let k = at.size.height.as_f32() / sharp.height as f32;
            for n in 0..sharp.bands.len() {
                let rows = sharp.rows(n);
                let edge = |row: u32| {
                    let y = at.origin.y.as_f32() + row as f32 * k;
                    px((y * self.scale).round() / self.scale)
                };
                let (top, bottom) = (edge(rows.start), edge(rows.end));
                if bottom <= bounds.top() || top >= bounds.bottom() {
                    continue;
                }
                match &sharp.bands[n] {
                    Some(piece) if send(piece) => bands.push((
                        Bounds::from_corners(point(at.left(), top), point(at.right(), bottom)),
                        // The first has the page's upper corners, the last its lower ones.
                        Corners {
                            top_left: if n == 0 { round } else { px(0.) },
                            top_right: if n == 0 { round } else { px(0.) },
                            bottom_left: if n + 1 == sharp.bands.len() {
                                round
                            } else {
                                px(0.)
                            },
                            bottom_right: if n + 1 == sharp.bands.len() {
                                round
                            } else {
                                px(0.)
                            },
                        },
                        piece,
                    )),
                    piece => {
                        waits |= piece.is_some();
                        whole = false;
                    }
                }
            }
        }
        if !whole {
            match &held.small {
                Some(small) if send(small) => {
                    let _ = window.paint_image(
                        at,
                        at,
                        Corners::all(round),
                        small.image.clone(),
                        0,
                        false,
                    );
                }
                small => waits |= small.is_some(),
            }
        }
        for (place, corners, piece) in bands {
            let _ = window.paint_image(place, place, corners, piece.image.clone(), 0, false);
        }
        waits
    }

    /// Held up in a take's place, the page as it is is the picked one.
    fn is_picked(&self, f: &Frame) -> bool {
        let of = (self.choosing.as_ref()).is_some_and(|c| c.holding && c.frame == f.id);
        of || self.picked.contains(&f.id)
    }

    /// The line round a frame: a hairline, or the accent's when it's picked, and a faint one of
    /// that while an agent is at it.
    fn edge(&self, f: &Frame, bounds: Bounds<Pixels>, inks: &Inks, window: &mut Window) {
        let picked = self.open.is_none() && self.is_picked(f);
        let (wide, color) = match picked {
            true => (px(1.5), inks.picked),
            false if self.open.is_none() && self.job_on(&f.id).is_some() => {
                (px(1.), inks.picked.opacity(0.45))
            }
            false => (px(1.), inks.line),
        };
        window.paint_quad(quad(
            self.on_screen(Area::of(f), bounds).dilate(wide),
            self.round(f) + wide,
            transparent_black(),
            wide,
            color,
            BorderStyle::Solid,
        ));
    }

    /// A frame's name over its left edge and how it stands, and its size under it when it's
    /// picked. While the arrows walk, the names one step away have the arrow that goes there.
    fn label(
        &self,
        f: &Frame,
        bounds: Bounds<Pixels>,
        inks: &Inks,
        window: &mut Window,
        cx: &mut App,
    ) {
        let at = self.on_screen(Area::of(f), bounds);
        let picked = self.is_picked(f);
        let near = (self.near.get(&f.id)).filter(|_| self.open.is_none() && self.walk.is_some());
        let roomy = ROW_GAP * self.cam.z >= LABEL_ROOM && at.size.width >= px(LABELLED);
        if !roomy && !picked {
            return;
        }
        // The one that has what can be done with it after its name.
        let shares =
            (picked && self.one().is_some()).then(|| self.line(f, bounds, &inks.font, window, cx));
        let left = at.left().max(bounds.left() + px(STICK));
        let avail = at.right() - left;
        let top = at.top() - px(self.label_gap() + LABEL_LINE);
        let name: SharedString = match near {
            Some(dir) => format!("{}{}", arrow(*dir), f.name).into(),
            None => f.name.clone().into(),
        };
        let mut font = inks.font.clone();
        if picked {
            font.weight = FontWeight::MEDIUM;
        }
        let ink = if picked { inks.picked } else { inks.name };
        let status = self.status(f);
        // A picked one's name is whole wherever there's room, whatever the frame's width.
        let most = match &shares {
            Some(line) => line.name,
            None if picked => px(f32::MAX),
            None => avail,
        };
        let Some(line) = cut(&name, &font, ink, most, window) else {
            return;
        };
        let wide = line.width();
        let _ = line.paint(
            point(left, top),
            px(LABEL_LINE),
            TextAlign::Left,
            None,
            window,
            cx,
        );
        if picked && self.one().is_some() {
            self.size_under(f, bounds, inks, window, cx);
        }
        let Some(status) = status else {
            return;
        };
        let at = left + wide + px(AFTER_NAME);
        // On its own in the row, it may run on past the frame, but not over the next one's name.
        let clear = (self.frames().iter())
            .filter(|o| o.x > f.x && (o.y - f.y).abs() * self.cam.z < LABEL_ROOM)
            .map(|o| self.on_screen(Area::of(o), bounds).left())
            .fold(bounds.right(), Pixels::min);
        let clear = shares.as_ref().map_or(clear, |line| line.end + px(8.));
        self.say_status(status, point(at, top), clear, inks, window, cx);
    }

    /// How large the picked frame is, under it, where nothing else is.
    fn size_under(
        &self,
        f: &Frame,
        bounds: Bounds<Pixels>,
        inks: &Inks,
        window: &mut Window,
        cx: &mut App,
    ) {
        if self.choosing.is_some() || self.open.is_some() || self.under(cx).is_some() {
            return;
        }
        let at = self.on_screen(Area::of(f), bounds);
        let left = at.left().max(bounds.left() + px(STICK));
        let words = size_only(f, self);
        let Some(line) = cut(&words, &inks.font, inks.faint, px(f32::MAX), window) else {
            return;
        };
        let spot = Bounds {
            origin: point(left, at.bottom() + px(UNDER)),
            size: size(line.width(), px(LABEL_LINE)),
        };
        if (self.frames().iter())
            .filter(|o| o.id != f.id)
            .any(|o| self.with_label(o, bounds).intersects(&spot))
        {
            return;
        }
        let _ = line.paint(
            spot.origin,
            px(LABEL_LINE),
            TextAlign::Left,
            None,
            window,
            cx,
        );
    }
}

impl DesignsView {
    /// After a frame's name, what an agent is at there after a ring that turns, or that it waits
    /// for the person: the ember dot, and a word. Then for how long, where there's room.
    fn say_status(
        &self,
        status: super::work::Status,
        at: Point<Pixels>,
        clear: Pixels,
        inks: &Inks,
        window: &mut Window,
        cx: &mut App,
    ) {
        use super::work::Status;
        if clear - at.x < px(RING) {
            return;
        }
        let middle = |tall: f32| at + point(px(0.), px((LABEL_LINE - tall) / 2.));
        // Ember is the person's turn, and a hollow dot is one nobody is at. Emerald is what's done
        // and wasn't seen yet.
        let dot = match status {
            Status::Works(..) => None,
            Status::New(_) => Some((inks.new, false)),
            Status::Waits(..) => Some((inks.ember, false)),
            Status::Left(_) => Some((inks.ember, true)),
            Status::Rests(_) => Some((inks.name, true)),
        };
        let lead = match dot {
            Some((color, hollow)) => {
                let dot = Bounds {
                    origin: middle(DOT),
                    size: size(px(DOT), px(DOT)),
                };
                let round = px(DOT / 2.); // scale: ok, a dot
                window.paint_quad(match hollow {
                    true => quad(
                        dot,
                        round,
                        transparent_black(),
                        px(1.5), // scale: ok, a dot's line
                        color,
                        BorderStyle::Solid,
                    ),
                    false => fill(dot, color).corner_radii(round),
                });
                DOT + AFTER_DOT
            }
            None => {
                let ring = Bounds {
                    origin: middle(RING),
                    size: size(px(RING), px(RING)),
                };
                crate::pr_card::paint_ring(ring, RING, inks.picked, inks.motion, window, cx);
                RING + AFTER_RING
            }
        };
        let said = status.words();
        let (words, color, clock) = match status {
            Status::New(took) => (said, inks.new, took),
            Status::Works(words, clock) => (words, inks.picked, clock),
            Status::Waits(words, clock) => (words, inks.ember_text, clock),
            Status::Left(words) => (words, inks.ink, None),
            Status::Rests(words) => (words, inks.name, None),
        };
        // Each whole or not at all: half of one says nothing the dot and the ring don't.
        let mut from = at + point(px(lead), px(0.));
        for (words, color) in [Some((words, color)), clock.map(|c| (c, inks.faint))]
            .into_iter()
            .flatten()
        {
            let line = cut(&words, &inks.font, color, px(f32::MAX), window);
            let Some(line) = line.filter(|l| l.width() <= clear - from.x - px(8.)) else {
                return;
            };
            let _ = line.paint(from, px(LABEL_LINE), TextAlign::Left, None, window, cx);
            from.x += line.width() + px(AFTER_NAME);
        }
    }
}

/// `words` on one line, cut short with an ellipsis past `most`. None: not even that fits.
fn cut(
    words: &SharedString,
    font: &Font,
    color: Hsla,
    most: Pixels,
    window: &Window,
) -> Option<ShapedLine> {
    cut_at(LABEL_TEXT, words, font, color, most, window)
}

/// `cut`, in letters of another size.
fn cut_at(
    letters: f32,
    words: &SharedString,
    font: &Font,
    color: Hsla,
    most: Pixels,
    window: &Window,
) -> Option<ShapedLine> {
    let size = crate::scale::to_rems(letters).to_pixels(window.rem_size());
    let shape = |words: SharedString| {
        let run = TextRun {
            len: words.len(),
            font: font.clone(),
            color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        window.text_system().shape_line(words, size, &[run], None)
    };
    let line = shape(words.clone());
    if line.width() <= most {
        return Some(line);
    }
    let end = line.index_for_x(most - size)?;
    let kept = words.get(..end)?.trim_end();
    (!kept.is_empty()).then(|| shape(format!("{kept}…").into()))
}
