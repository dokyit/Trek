//! Trek: the one face of a control, and the short ease between its states.
//!
//! A control is flat: a fill, an edge and its words. No gradient, no lip of light, no shadow
//! under it: only what floats over the page (a menu, a dialog) casts one. Three rules say how a
//! control shows its state, the same for every kind:
//!
//! - at rest it is as quiet as its kind allows ([`quiet`] shows nothing but its words);
//! - under the pointer, held or open it takes a step of the ink as its fill;
//! - what is on or chosen keeps that fill, so in a row of quiet controls the filled one is on.
//!
//! Every colour comes from the theme (its ink, its window colour, a button's own fill), so
//! Night, Paper and any theme of the user's follow.
//!
//! `hover` holds whether the pointer is over a control and `eased` turns that into a value that
//! travels over [`EASE`]; with reduced motion it's there at once.

use std::time::Duration;

use gpui::{App, BoxShadow, ElementId, Hsla, Rgba, Window, point, px};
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

fn clear() -> Hsla {
    gpui::transparent_black()
}

/// One state of a control's surface.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Face {
    pub fill: Hsla,
    /// The 1 px edge; clear for none.
    pub edge: Hsla,
    /// The words and icons on it.
    pub fg: Hsla,
}

impl Face {
    /// This face `t` of the way to `to`.
    pub fn toward(&self, to: &Face, t: f32) -> Face {
        Face {
            fill: mix(self.fill, to.fill, t),
            edge: mix(self.edge, to.edge, t),
            fg: mix(self.fg, to.fg, t),
        }
    }

    /// The edge as a ring inside the bounds, for a control with no border of its own, whose size
    /// a border would change.
    pub fn ring(&self) -> Vec<BoxShadow> {
        if self.edge.a <= 0. {
            return Vec::new();
        }
        vec![BoxShadow {
            color: self.edge,
            offset: point(px(0.), px(0.)),
            blur_radius: px(0.),
            spread_radius: px(1.),
            inset: true,
        }]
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

/// `dark` on a dark theme, `light` on a light one.
fn step(light: f32, dark: f32, cx: &App) -> f32 {
    if cx.theme().is_dark() { dark } else { light }
}

fn ink(fill: f32, edge: f32, fg: Hsla, cx: &App) -> Face {
    let ink = cx.theme().foreground;
    let at = |a: f32| if a <= 0. { clear() } else { ink.opacity(a) };
    Face {
        fill: at(fill),
        edge: at(edge),
        fg,
    }
}

/// A plain button: the app's ordinary action. Its words inside one thin line.
pub fn plain(fg: Hsla, cx: &App) -> Faces {
    let edge = step(0.16, 0.19, cx);
    Faces {
        rest: ink(0., edge, fg, cx),
        hover: ink(step(0.045, 0.07, cx), edge + 0.08, fg, cx),
        pressed: ink(step(0.10, 0.13, cx), edge + 0.08, fg, cx),
        chosen: ink(step(0.08, 0.11, cx), edge, fg, cx),
    }
}

/// A button in a colour of its own (`fill`, with `fill_hover` under the pointer): the main
/// action, a destructive one.
pub fn solid(fill: Hsla, fill_hover: Hsla, fg: Hsla) -> Faces {
    let face = |fill: Hsla| Face {
        fill,
        edge: clear(),
        fg,
    };
    let held = mix(fill, gpui::black(), 0.12);
    Faces {
        rest: face(fill),
        hover: face(fill_hover),
        pressed: face(held),
        chosen: face(held),
    }
}

/// How much of the ink is in the fill of what's chosen, on a light theme and on a dark one.
pub const CHOSEN: (f32, f32) = (0.115, 0.17);

/// A quiet button (an icon in a toolbar, the composer's row, Cancel beside the main action):
/// nothing but its words at rest, a soft fill under the pointer or while its menu is open, and a
/// firmer one while it's on, so the two are told apart. `fg_hover`: its words then.
pub fn quiet(fg: Hsla, fg_hover: Hsla, cx: &App) -> Faces {
    Faces {
        rest: ink(0., 0., fg, cx),
        hover: ink(step(0.055, 0.075, cx), 0., fg_hover, cx),
        pressed: ink(step(0.13, 0.18, cx), 0., fg_hover, cx),
        chosen: ink(step(CHOSEN.0, CHOSEN.1, cx), 0., fg_hover, cx),
    }
}

/// A text field: the plain button's line, a shade firmer. It comes up under the pointer; the
/// keyboard's ring is the field's own.
pub fn field(cx: &App) -> Faces {
    let fg = cx.theme().foreground;
    let rest = ink(0., step(0.18, 0.21, cx), fg, cx);
    let hover = ink(0., step(0.32, 0.36, cx), fg, cx);
    Faces {
        rest,
        hover,
        pressed: hover,
        chosen: rest,
    }
}

/// A segmented control's track, round its options: the plain button's line.
pub fn track(cx: &App) -> Face {
    ink(0., step(0.16, 0.19, cx), cx.theme().foreground, cx)
}

/// The chosen option in a [`track`]: filled as a quiet control that's on.
pub fn thumb(fg: Hsla, cx: &App) -> Face {
    quiet(fg, fg, cx).chosen
}

/// A check box or a radio button that's off: an empty shape with an edge that can be told from
/// the page, `hover` of the way to the pointer's.
pub fn mark(cx: &App) -> Faces {
    let fg = cx.theme().foreground;
    // 3:1 or more against the page, on Paper as on Night.
    let rest = ink(0., step(0.5, 0.44, cx), fg, cx);
    let hover = ink(0., step(0.65, 0.62, cx), fg, cx);
    Faces {
        rest,
        hover,
        pressed: hover,
        chosen: rest,
    }
}

/// WCAG's contrast between two opaque colours, 1 to 21.
pub fn contrast(a: Hsla, b: Hsla) -> f32 {
    let luminance = |c: Hsla| {
        let c = c.to_rgb();
        let ch = |v: f32| {
            if v <= 0.03928 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * ch(c.r) + 0.7152 * ch(c.g) + 0.0722 * ch(c.b)
    };
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// A switch's track off and on, for its `knob` (white, unless a theme says otherwise): off is as
/// much of `ink` as shows on the `page`, on is the `accent` (with some of the ink, where it's too
/// close to the page), and either goes darker until the knob shows on it. Each is 3:1 or more on
/// any page that's light or dark; on a middling grey one the knob comes first.
pub fn switch_tracks(page: Hsla, ink: Hsla, accent: Hsla, knob: Hsla) -> (Hsla, Hsla) {
    const SEEN: f32 = 3.05;
    let page = Hsla { a: 1., ..page };
    let until = |from: Hsla, to: Hsla, against: Hsla| {
        (0..=50)
            .map(|i| mix(from, to, i as f32 / 50.))
            .find(|c| contrast(*c, against) >= SEEN)
            .unwrap_or(to)
    };
    // Away from the knob: darker under a light one, lighter under a dark one.
    let away = if contrast(knob, gpui::black()) >= contrast(knob, gpui::white()) {
        gpui::black()
    } else {
        gpui::white()
    };
    let off = until(until(page, ink, page), away, knob);
    let on = until(until(Hsla { a: 1., ..accent }, ink, page), away, knob);
    (off, on)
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
    let key: ElementId = TransitionId::from((id.clone(), "face-hovered")).into();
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
        (id.clone(), "face-ease"),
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
        let half = mix(clear(), ember, 0.5).to_rgb();
        let full = Hsla::to_rgb(ember);
        assert!((half.r - full.r).abs() < 0.01 && (half.g - full.g).abs() < 0.01);
        assert!((half.a - 0.5).abs() < 0.01);
        assert_eq!(mix(ember, gpui::black(), 0.), ember);
        assert_eq!(mix(ember, gpui::black(), 1.), gpui::black());
    }

    /// A theme of the user's own may pick an accent its page swallows, or one as light as the
    /// knob: the switch still shows, on and off.
    #[test]
    fn a_switch_shows_whatever_a_theme_s_accent_is() {
        let c = |hex: u32| -> Hsla { gpui::rgb(hex).into() };
        let knob = gpui::white();
        for (page, ink) in [(0x0A101C, 0xE3E8F2), (0xFFFFFF, 0x171B24), (0xFAF6EA, 0x2A2A20)] {
            for accent in [0x10182A, 0xFAFAFA, 0xFFE94D, 0x000000, 0x3B82F6, 0x7F7F7F] {
                let (off, on) = switch_tracks(c(page), c(ink), c(accent), knob);
                for (name, track) in [("off", off), ("on", on)] {
                    let who = format!("{name}, accent {accent:06X} on {page:06X}");
                    assert!(contrast(track, knob) >= 3., "the knob: {who}");
                    assert!(contrast(track, c(page)) >= 3., "the track: {who}");
                }
            }
        }
    }
}
