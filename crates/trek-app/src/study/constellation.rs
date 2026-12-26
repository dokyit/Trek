//! What a concept map looks like at a glance: its claims as dots, laid out by what each needs
//! (foundations on the left, what they lead to on the right), the links between them as faint
//! curves, and each dot marked by how well it's held. The same picture, small, on each map's card
//! on the Study page; the map's own page (`map_view`) draws it large, with words.
//!
//! One language for every graph Study draws: a trail runs left to right, ink is what's held, a
//! ring is what's new, and ember only marks what's due (it needs the learner).

use crate::visualization::layout::{FlowLayout, flow_layout};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::*;
use trek_core::study::review::Memory;
use trek_i18n::t;

/// How a claim is held, as a dot shows it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Mark {
    /// Has recall cards nobody has reviewed yet.
    New,
    /// In its first reviews (minutes apart).
    Learning,
    /// Recalled well; `f32` is how likely it is to come to mind now (0–1).
    Solid(f32),
    /// Due for review: needs the learner.
    Due,
    /// Taught, with no cards to review.
    Bare,
}

impl Mark {
    pub fn of(memory: Option<&Memory>) -> Mark {
        match memory {
            None => Mark::Bare,
            Some(Memory::New) => Mark::New,
            Some(Memory::Learning) => Mark::Learning,
            Some(Memory::Due) => Mark::Due,
            Some(Memory::Solid(r)) => Mark::Solid(*r as f32),
        }
    }

    /// In words, for a tooltip or a legend.
    pub fn label(self) -> String {
        match self {
            Mark::New => t!("study-mark-new"),
            Mark::Learning => t!("study-mark-learning"),
            Mark::Solid(_) => t!("study-mark-solid"),
            Mark::Due => t!("study-mark-due"),
            Mark::Bare => t!("study-mark-bare"),
        }
    }
}

/// Where each claim sits, left to right by what it needs: `(x, y)` from 0 to 1 within the
/// picture, and the layout they came from.
pub fn positions(n: usize, edges: &[(usize, usize)]) -> (Vec<(f32, f32)>, FlowLayout) {
    let layout = flow_layout(n, edges, &vec![None; n]);
    let ranks = layout.ranks.max(1) as f32;
    let slots = layout.slots.max(1) as f32;
    let at = (0..n)
        .map(|v| {
            (
                (layout.rank[v] as f32 + 0.5) / ranks,
                (layout.x[v] + 0.5) / slots,
            )
        })
        .collect();
    (at, layout)
}

/// A dot's colours: (fill, ring), either may be clear.
pub fn dot_colors(mark: Mark, cx: &App) -> (Hsla, Hsla) {
    let fg = cx.theme().foreground;
    let clear = fg.opacity(0.);
    match mark {
        Mark::New => (clear, fg.opacity(0.55)),
        Mark::Learning => (fg.opacity(0.45), fg.opacity(0.45)),
        // Fainter as it's less likely to come to mind.
        Mark::Solid(r) => {
            let a = 0.55 + 0.45 * r.clamp(0., 1.);
            (fg.opacity(a), fg.opacity(a))
        }
        Mark::Due => {
            let e = crate::palette::needs_you(cx);
            (e, e)
        }
        // An empty slot: a faint fill in a faint ring, apart from Learning's grey.
        Mark::Bare => (fg.opacity(0.06), fg.opacity(0.28)),
    }
}

/// The small picture of a map: dots and curves filling the width it's given, `height` tall.
/// Nothing to draw (no claims) draws nothing.
pub fn thumbnail(
    marks: Vec<Mark>,
    edges: Vec<(usize, usize)>,
    height: f32,
    cx: &App,
) -> AnyElement {
    let n = marks.len();
    if n == 0 {
        return div().h(px(height)).into_any_element();
    }
    let (at, _) = positions(n, &edges);
    let colors: Vec<(Hsla, Hsla)> = marks.iter().map(|m| dot_colors(*m, cx)).collect();
    let line = cx.theme().foreground.opacity(0.16);
    // Dots shrink a little on a crowded map, so it reads as a constellation, not a smear.
    // scale: ok (40 and 16 count ideas; they aren't sizes)
    let r = if n > 40 {
        2.25
    } else if n > 16 {
        2.75
    } else {
        3.25
    };
    canvas(
        |_, _, _| {},
        move |b: Bounds<Pixels>, _: (), window: &mut Window, _: &mut App| {
            let pad = px(r + 3.);
            let w = b.size.width - pad * 2.;
            let h = b.size.height - pad * 2.;
            let p = |(x, y): (f32, f32)| point(b.origin.x + pad + w * x, b.origin.y + pad + h * y);
            for (a, z) in &edges {
                let (s, t) = (p(at[*a]), p(at[*z]));
                let mut path = PathBuilder::stroke(px(1.));
                path.move_to(s);
                let dx = (t.x - s.x) * 0.5;
                path.cubic_bezier_to(t, point(s.x + dx, s.y), point(t.x - dx, t.y));
                if let Ok(path) = path.build() {
                    window.paint_path(path, line);
                }
            }
            for (v, (fill, ring)) in colors.iter().enumerate() {
                let c = p(at[v]);
                dot(window, c, px(r), *fill, *ring);
            }
        },
    )
    .w_full()
    .h(px(height))
    .into_any_element()
}

/// A dot at `c`: filled, ringed, or both.
pub fn dot(window: &mut Window, c: Point<Pixels>, r: Pixels, fill: Hsla, ring: Hsla) {
    let bounds = Bounds::new(point(c.x - r, c.y - r), size(r * 2., r * 2.));
    window.paint_quad(
        gpui_kit::fill(bounds, fill)
            .corner_radii(r)
            .border_widths(px(1.25))
            .border_color(ring),
    );
}

#[cfg(test)]
mod tests {
    use super::positions;

    #[test]
    fn foundations_sit_left_of_what_they_lead_to() {
        // c0 → c1 → c2, and c3 on its own.
        let (at, _) = positions(4, &[(0, 1), (1, 2)]);
        assert!(at[0].0 < at[1].0 && at[1].0 < at[2].0);
        assert!(
            at.iter()
                .all(|(x, y)| (0. ..=1.).contains(x) && (0. ..=1.).contains(y))
        );
    }
}
