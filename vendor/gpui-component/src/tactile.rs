//! Trek: the tactile look of a control, and the short ease between its states.
//!
//! One idea, drawn the same way everywhere: a control is a key lit from above. A raised key
//! (a button, the chosen segment, a switch's knob) is a touch lighter at its top edge than at
//! its bottom, wears a 1 px lip of light just inside that edge, and a hairline of shade under
//! it. A well (a text field, a switch's track, a segmented control's track) is the opposite:
//! a touch darker than what it's cut into, with the shade inside its top edge. Pressing a key
//! turns it into a well for as long as it's held.
//!
//! Every colour comes from the theme (its ink, its window colour, a button's own fill), so
//! Night, Paper and any theme of the user's follow. The lip and the shade are box shadows: a
//! theme that turns shadows off, or scales them to nothing, gets flat keys with their borders.
//!
//! Each kind of control answers the pointer in its own way, over [`EASE`]: a key lifts (its
//! fill a step lighter, its border brighter), a quiet button's fill comes up from nothing, a
//! link's words and underline brighten. `hover` holds whether the pointer is over a control
//! and `eased` turns that into a value that travels; with reduced motion it's there at once.

use std::time::Duration;

use gpui::{
    App, Background, BoxShadow, ElementId, Hsla, Rgba, Window, linear_color_stop, linear_gradient,
    point, px,
};
use gpui_base::{Transition, TransitionId, transition};

use crate::ActiveTheme as _;

/// How long a control takes to answer the pointer.
pub const EASE: Duration = Duration::from_millis(130);

/// `a` to `b`, `t` of the way, channel by channel in sRGB (alpha too). Unlike a mix in HSL,
/// a fade from a clear colour doesn't pass through another hue.
pub fn mix(a: Hsla, b: Hsla, t: f32) -> Hsla {
    let t = t.clamp(0., 1.);
    if t <= 0. {
        return a;
    }
    if t >= 1. {
        return b;
    }
    let (x, y) = (a.to_rgb(), b.to_rgb());
    // A clear colour has no hue of its own: it takes the other's, so only the alpha travels.
    let (x, y) = match (x.a <= 0., y.a <= 0.) {
        (true, false) => (Rgba { a: 0., ..y }, y),
        (false, true) => (x, Rgba { a: 0., ..x }),
        _ => (x, y),
    };
    let ch = |p: f32, q: f32| p + (q - p) * t;
    Hsla::from(Rgba {
        r: ch(x.r, y.r),
        g: ch(x.g, y.g),
        b: ch(x.b, y.b),
        a: ch(x.a, y.a),
    })
}

fn white(a: f32) -> Hsla {
    gpui::hsla(0., 0., 1., a)
}

fn black(a: f32) -> Hsla {
    gpui::hsla(0., 0., 0., a)
}

/// One state of a control's surface.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Face {
    /// The fill at its top edge and at its bottom: a gradient when they differ.
    pub top: Hsla,
    pub bottom: Hsla,
    /// The 1 px edge.
    pub border: Hsla,
    /// The line just inside the top edge: light on a raised key, shade in a well.
    pub lip: Hsla,
    /// The hairline of shade under a raised key.
    pub drop: Hsla,
    /// The words and icons on it.
    pub fg: Hsla,
}

impl Face {
    /// This face `t` of the way to `to`.
    pub fn toward(&self, to: &Face, t: f32) -> Face {
        Face {
            top: mix(self.top, to.top, t),
            bottom: mix(self.bottom, to.bottom, t),
            border: mix(self.border, to.border, t),
            lip: mix(self.lip, to.lip, t),
            drop: mix(self.drop, to.drop, t),
            fg: mix(self.fg, to.fg, t),
        }
    }

    /// The fill.
    pub fn background(&self) -> Background {
        if self.top == self.bottom {
            self.top.into()
        } else {
            linear_gradient(
                180.,
                linear_color_stop(self.top, 0.),
                linear_color_stop(self.bottom, 1.),
            )
        }
    }

    /// The lip and the drop, for a control that draws its edge as a border.
    pub fn shadows(&self) -> Vec<BoxShadow> {
        self.shadows_with(None)
    }

    /// The lip and the drop, with the edge drawn as a ring inside the bounds: for a control
    /// with no border of its own, whose size a border would change.
    pub fn ringed(&self) -> Vec<BoxShadow> {
        self.shadows_with(Some(self.border))
    }

    fn shadows_with(&self, ring: Option<Hsla>) -> Vec<BoxShadow> {
        let mut out = Vec::with_capacity(3);
        if self.drop.a > 0. {
            out.push(BoxShadow {
                color: self.drop,
                offset: point(px(0.), px(1.)),
                blur_radius: px(1.5),
                spread_radius: px(0.),
                inset: false,
            });
        }
        if self.lip.a > 0. {
            // A hole one pixel in and one pixel down: what's left lit is the second row from
            // the top (the first is the edge's), fading round the top corners.
            out.push(BoxShadow {
                color: self.lip,
                offset: point(px(0.), px(1.)),
                blur_radius: px(0.),
                spread_radius: px(1.),
                inset: true,
            });
        }
        if let Some(ring) = ring.filter(|ring| ring.a > 0.) {
            out.push(BoxShadow {
                color: ring,
                offset: point(px(0.), px(0.)),
                blur_radius: px(0.),
                spread_radius: px(1.),
                inset: true,
            });
        }
        out
    }
}

/// A control's faces: at rest, under the pointer, held down, and chosen (a toggle that's on,
/// a button whose menu is open).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Faces {
    pub rest: Face,
    pub hover: Face,
    pub pressed: Face,
    pub chosen: Face,
}

impl Faces {
    /// The face to draw: `chosen` or the rest face, `t` of the way to the hovered one.
    pub fn at(&self, chosen: bool, t: f32) -> Face {
        if chosen {
            self.chosen
        } else {
            self.rest.toward(&self.hover, t)
        }
    }
}

/// What a dark theme's raised faces are glazed with: the ink, or on a tinted window (Night's
/// navy) a pale colour of the window's own hue, so a key belongs to its page and isn't a grey
/// laid over it.
fn glaze(cx: &App) -> Hsla {
    let theme = cx.theme();
    let window = theme.background;
    if theme.is_dark() && window.s > 0.12 {
        Hsla {
            h: window.h,
            s: window.s.min(0.5),
            l: 0.76,
            a: 1.,
        }
    } else {
        theme.foreground
    }
}

/// A raised key in the theme's own ink: the app's ordinary button. On a dark theme it's the
/// ink at a low strength, so it sits on any surface; on a light one it's the window colour
/// itself, shaded a little toward its foot.
pub fn key(fg: Hsla, cx: &App) -> Faces {
    let theme = cx.theme();
    let ink = theme.foreground;
    if theme.is_dark() {
        let ink = glaze(cx);
        let face = |top: f32, bottom: f32, border: f32, lip: Hsla, drop: f32| Face {
            top: ink.opacity(top),
            bottom: ink.opacity(bottom),
            border: ink.opacity(border),
            lip,
            drop: black(drop),
            fg,
        };
        Faces {
            rest: face(0.15, 0.07, 0.17, white(0.09), 0.34),
            hover: face(0.23, 0.13, 0.32, white(0.14), 0.34),
            pressed: face(0.045, 0.07, 0.24, black(0.34), 0.),
            chosen: face(0.16, 0.16, 0.26, white(0.), 0.),
        }
    } else {
        let paper = theme.background;
        let face = |top: f32, bottom: f32, border: f32, lip: Hsla, drop: f32| Face {
            top: mix(paper, ink, top),
            bottom: mix(paper, ink, bottom),
            border: ink.opacity(border),
            lip,
            drop: black(drop),
            fg,
        };
        Faces {
            rest: face(0., 0.04, 0.15, white(0.9), 0.07),
            hover: face(0.025, 0.075, 0.27, white(0.9), 0.10),
            pressed: face(0.10, 0.07, 0.27, black(0.10), 0.),
            chosen: face(0.09, 0.09, 0.24, white(0.), 0.),
        }
    }
}

/// A chip (a toolbar's pill, a filter): a key at half strength. It keeps its quiet fill, with
/// a hairline and a lip, and no drop: chips sit in rows, where a row of drops would be noise.
pub fn chip(fg: Hsla, cx: &App) -> Faces {
    let theme = cx.theme();
    let dark = theme.is_dark();
    let ink = if dark { glaze(cx) } else { theme.foreground };
    let face = |top: f32, bottom: f32, border: f32, lip: Hsla| Face {
        top: ink.opacity(top),
        bottom: ink.opacity(bottom),
        border: ink.opacity(border),
        lip,
        drop: black(0.),
        fg,
    };
    if dark {
        Faces {
            rest: face(0.10, 0.055, 0.12, white(0.08)),
            hover: face(0.16, 0.10, 0.22, white(0.12)),
            pressed: face(0.05, 0.07, 0.15, black(0.26)),
            chosen: face(0.14, 0.14, 0.20, white(0.)),
        }
    } else {
        Faces {
            rest: face(0.03, 0.055, 0.07, white(0.85)),
            hover: face(0.055, 0.09, 0.15, white(0.85)),
            pressed: face(0.105, 0.085, 0.17, black(0.07)),
            chosen: face(0.085, 0.085, 0.15, white(0.)),
        }
    }
}

/// A raised key in a colour of its own (`fill`, with `fill_hover` under the pointer): the
/// main action, a destructive one. Lighter at the top, a darker edge, a lip of light.
pub fn solid(fill: Hsla, fill_hover: Hsla, fg: Hsla, cx: &App) -> Faces {
    let dark = cx.theme().is_dark();
    let (w, k) = (white(1.), black(1.));
    let face = |c: Hsla, lift: f32, edge: f32, lip: Hsla, drop: f32| Face {
        top: mix(c, w, lift),
        bottom: c,
        border: mix(c, k, edge),
        lip,
        drop: black(drop),
        fg,
    };
    let drop = if dark { 0.35 } else { 0.16 };
    let held = mix(fill, k, 0.10);
    // Under the pointer the top of the key catches more light, its edge darkens and its drop
    // deepens; the fill itself barely moves, so the key reads as lit rather than washed out.
    let lit = Face {
        top: mix(fill, w, 0.22),
        bottom: mix(fill, fill_hover, 0.2),
        border: mix(fill, k, 0.32),
        lip: white(0.62),
        drop: black(drop + 0.14),
        fg,
    };
    Faces {
        rest: face(fill, 0.14, 0.26, white(0.36), drop),
        hover: lit,
        pressed: Face {
            top: mix(fill, k, 0.16),
            bottom: held,
            border: mix(fill, k, 0.34),
            lip: black(0.20),
            drop: black(0.),
            fg,
        },
        chosen: Face {
            top: held,
            bottom: held,
            border: mix(fill, k, 0.30),
            lip: black(0.),
            drop: black(0.),
            fg,
        },
    }
}

/// A quiet button (an icon in a toolbar, Cancel beside the main action): nothing at rest, a
/// soft fill that comes up under the pointer, with `fg_hover` for its words.
pub fn quiet(fg: Hsla, fg_hover: Hsla, cx: &App) -> Faces {
    let theme = cx.theme();
    let ink = theme.foreground;
    let (hover, pressed, chosen) = if theme.is_dark() {
        (0.085, 0.15, 0.115)
    } else {
        (0.06, 0.11, 0.085)
    };
    let clear = black(0.);
    // The hairline comes up with the fill, so a quiet button under the pointer has an edge as
    // its raised neighbours do.
    let face = |fill: f32, edge: f32, fg: Hsla| Face {
        top: ink.opacity(fill),
        bottom: ink.opacity(fill),
        border: ink.opacity(edge),
        lip: clear,
        drop: clear,
        fg,
    };
    Faces {
        rest: face(0., 0., fg),
        hover: face(hover, 0.10, fg_hover),
        pressed: face(pressed, 0.14, fg_hover),
        chosen: face(chosen, 0.10, fg_hover),
    }
}

/// A well: what a text field, a switch's track or a segmented control's track is cut into.
/// `rest` and `hover` differ by the edge alone. Their `lip` is shade, not light.
pub fn well(cx: &App) -> Faces {
    let theme = cx.theme();
    let ink = theme.foreground;
    let dark = theme.is_dark();
    let face = |fill: Hsla, border: f32, lip: f32| Face {
        top: fill,
        bottom: fill,
        border: ink.opacity(border),
        lip: black(lip),
        drop: black(0.),
        fg: ink,
    };
    let (fill, lip) = if dark {
        (black(0.22), 0.30)
    } else {
        (ink.opacity(0.035), 0.055)
    };
    Faces {
        rest: face(fill, if dark { 0.13 } else { 0.14 }, lip),
        hover: face(fill, if dark { 0.22 } else { 0.24 }, lip),
        pressed: face(fill, if dark { 0.22 } else { 0.24 }, lip),
        chosen: face(fill, if dark { 0.13 } else { 0.14 }, lip),
    }
}

/// A text field: a well to type in. On a dark theme it's darker than what it's cut into; on a
/// light one it keeps the paper's own colour (a grey field reads as one that's off) and is a
/// well by its edge and the shade inside its top alone.
pub fn field(cx: &App) -> Faces {
    let mut faces = well(cx);
    if !cx.theme().is_dark() {
        let ink = cx.theme().foreground;
        for (face, edge) in [
            (&mut faces.rest, 0.17),
            (&mut faces.hover, 0.30),
            (&mut faces.pressed, 0.30),
            (&mut faces.chosen, 0.17),
        ] {
            (face.top, face.bottom) = (ink.opacity(0.012), ink.opacity(0.012));
            face.border = ink.opacity(edge);
            face.lip = black(0.07);
        }
    }
    faces
}

/// The chosen option of a segmented control: a key that stands clear of the well it sits in.
pub fn thumb(fg: Hsla, cx: &App) -> Face {
    let mut face = key(fg, cx).rest;
    if cx.theme().is_dark() {
        let ink = glaze(cx);
        face.top = ink.opacity(0.27);
        face.bottom = ink.opacity(0.18);
        face.border = ink.opacity(0.22);
        face.lip = white(0.11);
        face.drop = black(0.40);
    }
    face
}

/// A switch's or slider's knob in `fill`: a small raised key, lighter at its top, with its
/// drop and a hairline edge.
pub fn knob(fill: Hsla, cx: &App) -> (Background, Vec<BoxShadow>) {
    let dark = cx.theme().is_dark();
    let face = linear_gradient(
        180.,
        linear_color_stop(mix(fill, white(1.), 0.35), 0.),
        linear_color_stop(mix(fill, black(1.), 0.07), 1.),
    );
    let shadows = vec![
        BoxShadow {
            color: black(if dark { 0.5 } else { 0.24 }),
            offset: point(px(0.), px(1.)),
            blur_radius: px(2.5),
            spread_radius: px(0.),
            inset: false,
        },
        BoxShadow {
            color: black(if dark { 0.25 } else { 0.10 }),
            offset: point(px(0.), px(0.)),
            blur_radius: px(0.),
            spread_radius: px(0.5),
            inset: false,
        },
    ];
    (face, shadows)
}

/// A link's underline for `ink`, `t` of the way to hovered: soft at rest, the ink itself under
/// the pointer.
pub fn underline(ink: Hsla, t: f32) -> Hsla {
    ink.opacity(0.38 + 0.62 * t.clamp(0., 1.))
}

/// Whether the pointer is over the control `id`, as its `on_hover` last said (the returned
/// setter is that listener's body). Kept with the element: gone when it stops being drawn.
pub fn hover(
    id: &ElementId,
    window: &mut Window,
    cx: &mut App,
) -> (bool, impl Fn(bool, &mut App) + Clone + 'static) {
    let key: ElementId = TransitionId::from((id.clone(), "tactile-hovered")).into();
    let state = window.use_keyed_state(key, cx, |_, _| false);
    let hovered = *state.read(cx);
    (hovered, move |now: bool, cx: &mut App| {
        if *state.read(cx) != now {
            state.update(cx, |hovered, cx| {
                *hovered = now;
                cx.notify();
            });
        }
    })
}

/// `on` as a value that travels between 0 and 1 over [`EASE`], turning round where it is when
/// `on` changes mid-way. At its target at once with reduced motion.
pub fn eased(id: &ElementId, on: bool, window: &mut Window, cx: &mut App) -> f32 {
    let easing = cx.theme().motion_tokens().easing_move.clone();
    transition(
        (id.clone(), "tactile-ease"),
        if on { 1.0_f32 } else { 0.0 },
        Transition::new(EASE).easing(easing),
        window,
        cx,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fade_from_clear_keeps_the_hue() {
        let ember = gpui::rgb(0xFF7A3D).into();
        let half = mix(black(0.), ember, 0.5).to_rgb();
        let full = Hsla::to_rgb(ember);
        assert!((half.r - full.r).abs() < 0.01 && (half.g - full.g).abs() < 0.01);
        assert!((half.a - 0.5).abs() < 0.01);
        assert_eq!(mix(ember, black(1.), 0.), ember);
        assert_eq!(mix(ember, black(1.), 1.), black(1.));
    }

    #[test]
    fn a_face_with_no_lip_or_drop_casts_nothing() {
        let clear = black(0.);
        let flat = Face {
            top: white(1.),
            bottom: white(1.),
            border: clear,
            lip: clear,
            drop: clear,
            fg: black(1.),
        };
        assert!(flat.shadows().is_empty());
        assert!(flat.ringed().is_empty());
        assert_eq!(flat.background(), Background::from(white(1.)));
        let lit = Face {
            lip: white(0.3),
            drop: black(0.2),
            border: black(0.5),
            ..flat
        };
        assert_eq!(lit.shadows().len(), 2);
        assert_eq!(lit.ringed().len(), 3);
    }

    #[test]
    fn hover_travels_between_rest_and_hover_only() {
        let face = |a: f32| Face {
            top: white(a),
            bottom: white(a),
            border: white(a),
            lip: white(a),
            drop: black(a),
            fg: white(1.),
        };
        let faces = Faces {
            rest: face(0.1),
            hover: face(0.3),
            pressed: face(0.5),
            chosen: face(0.7),
        };
        assert_eq!(faces.at(false, 0.), faces.rest);
        assert_eq!(faces.at(false, 1.), faces.hover);
        assert_eq!(faces.at(true, 0.4), faces.chosen);
        let mid = faces.at(false, 0.5);
        assert!((mid.top.a - 0.2).abs() < 0.01);
    }
}
