//! Charts of values: bars, lines, a donut, stat tiles, tables, heatmaps and treemaps.

use super::layout::{Rect, Scale, slices, spread, squarify};
use super::{
    Frame, Look, NONE, format_number, format_tick, marks, readout, series_colors, tone, with_unit,
};
use crate::context_popover::figures;
use crate::scale::{radius, text};
use crate::ui::Tip as _;
use gpui_kit::component::{Icon, StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::cell::Cell;
use std::f32::consts::{FRAC_PI_2, TAU};
use std::rc::Rc;
use trek_core::visualization::{
    BarMark, DonutPart, LineSeries, SemanticTone, StatTile, TableCell, TreemapItem,
};
use trek_i18n::t;

use crate::assets::Lucide;
use crate::fluent;

// ---------- painting ----------

pub(super) fn hline(window: &mut Window, x: Pixels, y: Pixels, w: Pixels, color: Hsla) {
    window.paint_quad(fill(Bounds::new(point(x, y), size(w, px(1.))), color));
}

pub(super) fn vline(window: &mut Window, x: Pixels, y: Pixels, h: Pixels, color: Hsla) {
    window.paint_quad(fill(Bounds::new(point(x, y), size(px(1.), h)), color));
}

pub(super) fn dot(window: &mut Window, c: Point<Pixels>, r: Pixels, color: Hsla) {
    window.paint_quad(
        fill(
            Bounds::new(point(c.x - r, c.y - r), size(r * 2., r * 2.)),
            color,
        )
        .corner_radii(r),
    );
}

/// A line through `pts`, straight from value to value: a curve would show values nobody gave. Its
/// corners are only just rounded.
fn trace(path: &mut PathBuilder, pts: &[Point<Pixels>]) {
    super::diagrams::elbow(path, pts, 1.5);
}

/// The ground between `pts` and `base`, for a wash under a line.
fn under(pts: &[Point<Pixels>], base: Pixels) -> PathBuilder {
    let mut path = PathBuilder::fill();
    path.move_to(point(pts[0].x, base));
    for p in pts {
        path.line_to(*p);
    }
    path.line_to(point(pts[pts.len() - 1].x, base));
    path.close();
    path
}

/// An axis label `w` wide centred on `frac` of its row.
fn centred_at(frac: f32, w: f32) -> Div {
    div()
        .absolute()
        .top_0()
        .left(relative(frac))
        .ml(px(-w / 2.))
        .w(px(w))
        .flex()
        .justify_center()
}

fn caption(text: String, look: &Look) -> Div {
    div()
        .text_size(px(text::META))
        .text_color(look.muted)
        .child(text)
}

/// An axis's name with the unit its values are in, whichever of them there is.
fn axis_name(label: Option<&str>, unit: Option<&str>) -> Option<String> {
    match (label.filter(|label| !label.is_empty()), unit) {
        (Some(label), Some(unit)) => Some(format!("{label} ({unit})")),
        (label, unit) => label.or(unit).map(str::to_string),
    }
}

/// Which of `n` names along an axis `across` wide to show when each takes `each`: evenly spread,
/// always the first and the last, and none so near the last that they meet.
fn thinned(n: usize, across: f32, each: f32) -> Vec<usize> {
    if n < 2 {
        return (0..n).collect();
    }
    // The first and the last stand inside the axis, so a name next to one has half its width less.
    let step = across / (n - 1) as f32;
    let every = (1..n)
        .find(|every| step * *every as f32 >= each * if n > 2 { 1.5 } else { 1. })
        .or_else(|| (1..n).find(|every| step * *every as f32 >= each))
        .unwrap_or(n - 1);
    let mut shown: Vec<usize> = (0..n - 1).step_by(every).collect();
    // The last is always there; one before it too near gives way.
    while shown.len() > 1 && n - 1 - shown[shown.len() - 1] < every {
        shown.pop();
    }
    shown.push(n - 1);
    shown
}

/// The size of a headline figure: `long` when it's words or more digits than the display size holds.
fn figure_size(value: &str, long: f32) -> f32 {
    let short = value.chars().nth(10).is_none();
    if short { text::DISPLAY_S } else { long }
}

/// The tallest a list of rows runs on down an answer: past it, it scrolls in place.
const TALL: f32 = 480.;

// ---------- bar ----------

/// Roughly how wide `text` draws at the label size: for the room it needs, not to place it.
pub(super) fn text_width(text: &str) -> f32 {
    text.chars()
        .map(|c| if c.is_ascii() { 6.5 } else { 9. })
        .sum()
}

/// A part of a whole for reading: nothing that is there reads as 0%, nor all but a sliver as 100%.
pub(super) fn share(value: f64, total: f64) -> String {
    let share = value / total * 100.;
    if share <= 0. {
        "0%".into()
    } else if share < 1. {
        "<1%".into()
    } else if share < 100. && share >= 99.5 {
        ">99%".into()
    } else {
        format!("{share:.0}%")
    }
}

/// How much of the width names down the side may take: more in a narrow column, where the same
/// words are a larger part of it.
pub(super) fn names_share(frame: &Frame) -> f32 {
    if frame.narrow() { 0.42 } else { 0.34 }
}

pub(super) fn bars(
    bars: &[BarMark],
    x_label: Option<&str>,
    y_label: Option<&str>,
    unit: Option<&str>,
    frame: &Frame,
    cx: &App,
) -> AnyElement {
    let look = &frame.look;
    let n = bars.len();
    // Every bar says its value, so there is no axis to read and the longest takes the whole width.
    let lo = bars.iter().map(|b| b.value).fold(0f64, f64::min);
    let hi = bars.iter().map(|b| b.value).fold(0f64, f64::max);
    let hi = if hi > lo { hi } else { lo + 1. };
    let at = move |v: f64| ((v - lo) / (hi - lo)) as f32;
    let zero = at(0.);
    let colors = marks(bars.iter().map(|b| b.tone), cx);
    // A short unit goes on each value, a long one once, over the bars.
    let long = unit.is_some_and(|unit| unit.chars().count() > 5);
    let values: Vec<String> = bars
        .iter()
        .map(|bar| with_unit(format_number(bar.value), unit.filter(|_| !long)))
        .collect();
    let longest = bars.iter().map(|b| text_width(&b.label)).fold(0., f32::max);
    // Names beside the bars take what they need, up to a share of the width; past that they wrap,
    // and in a narrow column long ones stand over their bars instead.
    let most = (frame.width * names_share(frame)).clamp(72., 240.);
    let over = frame.narrow() && longest + 18. > most;
    let label_w = if over { 0. } else { (longest + 18.).min(most) };
    let tight = n > 20;
    let thick = if tight { 12. } else { 18. };
    let row = if tight { 20. } else { 30. };
    let widest = values.iter().map(|v| text_width(v)).fold(0., f32::max) + 16.;
    let track = (frame.width - label_w).max(80.);
    // Room either side of the bars for the values written at their ends.
    let room = |negative: bool| {
        let any = bars.iter().any(|b| (b.value < 0.) == negative);
        if any { widest.min(track * 0.4) } else { 0. }
    };
    let (before, after) = (room(true), room(false));
    let hairline = look.hairline;
    // Each bar has its name and its value on it, so what the axes are called is one quiet line.
    let named: Vec<&str> = [x_label, y_label, unit.filter(|_| long)]
        .into_iter()
        .flatten()
        .filter(|l| !l.is_empty())
        .collect();
    let head = (!named.is_empty()).then(|| caption(named.join(" · "), look).pb(px(6.)));
    let rows = bars.iter().enumerate().map(|(ix, bar)| {
        let color = colors[ix];
        let grown = frame.arrive(ix, n);
        let end = zero + (at(bar.value) - zero) * grown;
        let (left, right) = (zero.min(end), zero.max(end));
        let negative = bar.value < 0.;
        let presence = frame.presence(ix);
        let hovered = frame.hover == Some(ix);
        let name = |lines: usize| {
            frame.named(
                div()
                    .w_full()
                    .line_clamp(lines)
                    .text_size(px(text::LABEL))
                    .line_height(px(15.))
                    .text_color(look.fg.opacity(if hovered { 1. } else { 0.86 * presence })),
                "barname",
                ix,
                &bar.label,
            )
        };
        let value = div()
            .absolute()
            .top_0()
            .h_full()
            .flex()
            .items_center()
            .font_features(figures())
            .font_medium()
            .text_size(px(text::LABEL))
            .text_color(look.fg.opacity(if hovered { 1. } else { 0.86 * presence }))
            .when(!negative, |el| el.left(relative(right)).pl(px(8.)))
            .when(negative, |el| el.right(relative(1. - left)).pr(px(8.)))
            .opacity(grown)
            .whitespace_nowrap()
            .child(values[ix].clone());
        let mark = div()
            .absolute()
            .top(px((row - thick) / 2.))
            .h(px(thick))
            .w(relative(right - left))
            // A value too small for the scale is still there.
            .when(bar.value != 0., |el| el.min_w(px(2.)))
            // Square at the baseline, rounded at the value's end.
            .when(!negative, |el| {
                el.left(relative(zero)).rounded_r(px(radius::TAG))
            })
            .when(negative, |el| {
                el.right(relative(1. - zero)).rounded_l(px(radius::TAG))
            })
            .bg(color.opacity(if hovered { 1. } else { 0.92 * presence }));
        let track = div().relative().h(px(row)).child(
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .left(px(before))
                .right(px(after))
                .child(
                    div()
                        .absolute()
                        .top(px(1.))
                        .bottom(px(1.))
                        .left(relative(zero))
                        .w(px(1.))
                        .bg(hairline),
                )
                .child(mark)
                .child(value),
        );
        let el = div()
            .id(frame.id("bar", ix))
            .test_support()
            .w_full()
            .on_hover(frame.on_hover(ix));
        if over {
            el.flex()
                .flex_col()
                .pt(px(4.))
                .child(name(2))
                .child(track.w_full())
        } else {
            el.flex()
                .items_center()
                .min_h(px(row))
                .child(div().w(px(label_w)).flex_none().pr_3().child(name(2)))
                .child(track.flex_1().min_w_0())
        }
    });
    v_flex()
        .id(frame.id("barchart", 0))
        .test_support()
        .w_full()
        .children(head)
        .children(rows)
        .into_any_element()
}

// ---------- line ----------

/// The height a line's name takes at its end.
const END_ROW: f32 = 20.;

/// The places in `values` with a value, in unbroken runs: nothing is drawn across a gap.
fn runs(values: &[Option<f64>]) -> Vec<Vec<(usize, f64)>> {
    let mut out: Vec<Vec<(usize, f64)>> = Vec::new();
    let mut open = false;
    for (i, value) in values.iter().enumerate() {
        match (value, open) {
            (Some(v), true) => out.last_mut().expect("an open run").push((i, *v)),
            (Some(v), false) => out.push(vec![(i, *v)]),
            (None, _) => {}
        }
        open = value.is_some();
    }
    out
}

/// The lines' names in a row, where there's no room for them at the lines' ends.
fn legend(labels: &[(String, Hsla)], frame: &Frame) -> AnyElement {
    let look = &frame.look;
    let n = labels.len();
    h_flex()
        .flex_wrap()
        .gap_x(px(6.))
        .ml(px(-6.))
        .children(
            labels
                .iter()
                .enumerate()
                .map(|(ix, (label, color))| key(ix, n, label, *color, frame, look)),
        )
        .into_any_element()
}

/// One line's name with its stroke before it: a click switches the line off or on, and hovering
/// picks it out.
fn key(ix: usize, n: usize, label: &str, color: Hsla, frame: &Frame, look: &Look) -> AnyElement {
    let off = frame.hidden.contains(&ix);
    h_flex()
        .id(frame.id("legend", ix))
        .test_support()
        .min_w_0()
        .max_w_full()
        .gap(px(6.))
        .h(px(20.))
        .px(px(6.))
        .rounded(px(fluent::control(radius::CONTROL)))
        .cursor_pointer()
        .hover(|s| s.bg(look.fg.opacity(0.05)))
        .on_hover(frame.on_hover(ix))
        .on_click(frame.toggle(ix, n))
        .child(
            div()
                .flex_none()
                .w(px(10.))
                .h(px(3.))
                .rounded_full()
                .bg(if off { look.muted.opacity(0.4) } else { color }),
        )
        .child(
            frame.named(
                div()
                    .min_w_0()
                    .truncate()
                    .text_size(px(text::LABEL))
                    .text_color(if off {
                        look.muted.opacity(0.7)
                    } else {
                        look.fg.opacity(0.86 * frame.presence(ix))
                    })
                    .when(off, |el| el.line_through()),
                "seriesname",
                ix,
                label,
            ),
        )
        .into_any_element()
}

pub(super) fn line(
    x_labels: &[String],
    series: &[LineSeries],
    area: bool,
    x_label: Option<&str>,
    y_label: Option<&str>,
    unit: Option<&str>,
    frame: &Frame,
    cx: &App,
) -> AnyElement {
    let look = frame.look.clone();
    let narrow = frame.narrow();
    let n = x_labels.len();
    let visible: Vec<usize> = (0..series.len())
        .filter(|i| !frame.hidden.contains(i))
        .collect();
    let (min, max) = visible
        .iter()
        .flat_map(|i| series[*i].values.iter().flatten())
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| {
            (lo.min(*v), hi.max(*v))
        });
    // Every line with values may be switched off, leaving one that has none.
    let (min, max) = if min <= max { (min, max) } else { (0., 1.) };
    // Include zero unless the values sit far from it: a line's shape matters more than its base.
    let lo = if min >= 0. && min <= max * 0.5 {
        0.
    } else {
        min
    };
    let scale = Scale::nice(lo, max, if narrow { 3 } else { 4 });
    let ticks = scale.ticks();
    let colors = series_colors(series.iter().map(|s| s.tone), cx);
    // Taller as it gets wider, so a slope keeps its shape.
    let plot_h = if narrow {
        160.
    } else {
        (frame.width * 0.3).clamp(190., 260.)
    };
    // A sign goes on every figure of the axis; any other unit once, with the name over it.
    let sign = unit.filter(|u| matches!(*u, "$" | "€" | "£" | "¥" | "%"));
    let short = unit.filter(|u| u.chars().count() <= 5);
    let tick_text: Vec<String> = ticks
        .iter()
        .map(|t| with_unit(format_tick(*t, scale.step), sign))
        .collect();
    let axis_w = tick_text
        .iter()
        .map(|t| t.chars().count() as f32 * 6.8)
        .fold(0., f32::max)
        .clamp(18., 84.)
        + 10.;
    // Each line is named at its own end where there's room, so no eye has to travel to a key and
    // back; one line says its latest value there instead.
    let ends: Vec<Option<(usize, f64)>> = series
        .iter()
        .map(|s| {
            let last = s.values.iter().rposition(Option::is_some)?;
            Some((last, s.values[last]?))
        })
        .collect();
    let longest = series
        .iter()
        .map(|s| text_width(&s.label))
        .fold(0., f32::max);
    let beside = series.len() > 1
        && frame.width >= 490.
        && longest <= 210.
        && series.len() as f32 * END_ROW <= plot_h;
    let latest = (series.len() == 1)
        .then(|| ends[0].map(|(_, v)| with_unit(format_number(v), short)))
        .flatten();
    let end_w = if beside {
        longest.min(170.) + 34.
    } else {
        latest.as_ref().map_or(10., |v| text_width(v) + 16.)
    };
    let latest_said = latest.is_some() && short.is_some();
    let reveal = frame.arrive(0, 1);
    let bounds: Rc<Cell<Bounds<Pixels>>> = Rc::new(Cell::new(Bounds::default()));
    let paint = {
        let bounds = bounds.clone();
        let data: Vec<(Vec<Option<f64>>, Hsla, f32)> = visible
            .iter()
            .map(|i| {
                let strength = match frame.hover {
                    Some(h) if h != *i && visible.contains(&h) => 0.22,
                    _ => 1.,
                };
                (series[*i].values.clone(), colors[*i], strength)
            })
            .collect();
        let (grid, hairline, gap, ticks, cursor) = (
            look.grid,
            look.hairline,
            look.gap,
            ticks.clone(),
            frame.cursor,
        );
        let single = visible.len() == 1;
        let count = visible.len().max(1);
        move |b: Bounds<Pixels>, _: (), window: &mut Window, _: &mut App| {
            bounds.set(b);
            let at = |i: usize, v: f64| {
                point(
                    b.origin.x + b.size.width * (i as f32 / (n - 1) as f32),
                    b.origin.y + b.size.height * (1. - scale.frac(v)),
                )
            };
            for t in &ticks {
                let y = b.origin.y + b.size.height * (1. - scale.frac(*t));
                hline(
                    window,
                    b.origin.x,
                    y,
                    b.size.width,
                    if *t == 0. {
                        hairline.opacity(1.8)
                    } else {
                        grid
                    },
                );
            }
            let base =
                b.origin.y + b.size.height * (1. - scale.frac(0f64.clamp(scale.lo, scale.hi)));
            // The entrance draws the lines in from the left.
            let clip = Bounds::new(
                b.origin - point(px(8.), px(8.)),
                size(b.size.width * reveal + px(16.), b.size.height + px(16.)),
            );
            window.with_content_mask(Some(ContentMask { bounds: clip }), |window| {
                for (run, color, strength) in data.iter().flat_map(|(values, color, k)| {
                    runs(values).into_iter().map(move |r| (r, color, k))
                }) {
                    let pts: Vec<Point<Pixels>> = run.iter().map(|(i, v)| at(*i, *v)).collect();
                    if let [alone] = pts[..] {
                        // A gap on either side: there is no line to show it.
                        dot(window, alone, px(3.), color.opacity(*strength));
                        continue;
                    }
                    if area || single {
                        // Overlapping washes muddy each other: the more lines, the fainter each.
                        // A flat wash, not a gradient: washes blended toward transparent go grey.
                        let wash = if area {
                            if count > 1 { 0.07 } else { 0.16 }
                        } else {
                            0.08
                        } * strength;
                        if let Ok(p) = under(&pts, base).build() {
                            window.paint_path(p, color.opacity(wash));
                        }
                    }
                    let mut stroke = PathBuilder::stroke(px(2.));
                    trace(&mut stroke, &pts);
                    if let Ok(p) = stroke.build() {
                        window.paint_path(p, color.opacity(*strength));
                    }
                }
            });
            match cursor {
                Some(ix) if ix < n => {
                    let x = b.origin.x + b.size.width * (ix as f32 / (n - 1) as f32);
                    vline(window, x, b.origin.y, b.size.height, hairline.opacity(2.2));
                    for (values, color, strength) in &data {
                        let Some(value) = values[ix] else { continue };
                        let c = at(ix, value);
                        dot(window, c, px(6.), gap);
                        dot(window, c, px(4.), color.opacity(strength.max(0.5)));
                    }
                }
                _ if reveal >= 1. => {
                    // The latest value, marked at each line's end.
                    for (values, color, strength) in &data {
                        let Some(last) = values.iter().rposition(Option::is_some) else {
                            continue;
                        };
                        let c = at(last, values[last].unwrap_or_default());
                        dot(window, c, px(5.), gap);
                        dot(window, c, px(3.), color.opacity(*strength));
                    }
                }
                _ => {}
            }
        }
    };
    let state = frame.state();
    let move_state = state.clone();
    let move_bounds = bounds.clone();
    let plot = div()
        .id(frame.id("lineplot", 0))
        .test_support()
        .relative()
        .flex_1()
        .min_w_0()
        .h(px(plot_h))
        .on_mouse_move(move |e: &MouseMoveEvent, _, cx| {
            let b = move_bounds.get();
            if b.size.width <= px(0.) || !b.contains(&e.position) {
                return;
            }
            let frac = f32::from(e.position.x - b.origin.x) / f32::from(b.size.width);
            let ix = (frac * (n - 1) as f32).round().clamp(0., (n - 1) as f32) as usize;
            Frame::set_cursor(&move_state, Some(ix), cx);
        })
        .on_hover(move |hovered, _, cx| {
            if !hovered {
                Frame::set_cursor(&state, None, cx);
            }
        })
        .child(canvas(|_, _, _| {}, paint).size_full())
        .when_some(frame.cursor.filter(|c| *c < n), |el, ix| {
            let frac = ix as f32 / (n - 1) as f32;
            // Listed as the lines stand there, highest first.
            let mut standing = visible.clone();
            standing.sort_by(|a, b| {
                let at = |i: &usize| series[*i].values[ix].unwrap_or(f64::NEG_INFINITY);
                at(b).total_cmp(&at(a))
            });
            let tip = readout(&look, cx)
                .absolute()
                .top(px(6.))
                .min_w(px(120.))
                .when(frac <= 0.55, |el| el.left(relative(frac)).ml(px(12.)))
                .when(frac > 0.55, |el| el.right(relative(1. - frac)).mr(px(12.)))
                .child(
                    div()
                        .text_size(px(text::META))
                        .text_color(look.muted)
                        .child(x_labels[ix].clone()),
                )
                .children(standing.iter().map(|i| {
                    h_flex()
                        .gap(px(8.))
                        .child(div().w(px(10.)).h(px(3.)).rounded_full().bg(colors[*i]))
                        .child(
                            div()
                                .font_features(figures())
                                .font_semibold()
                                .text_color(look.fg)
                                .child(match series[*i].values[ix] {
                                    Some(value) => with_unit(format_number(value), unit),
                                    None => NONE.to_string(),
                                }),
                        )
                        .child(
                            div()
                                .text_color(look.muted)
                                .truncate()
                                .child(series[*i].label.clone()),
                        )
                }));
            el.child(tip)
        });
    let y_axis = div()
        .relative()
        .w(px(axis_w))
        .flex_none()
        .h(px(plot_h))
        .children(ticks.iter().zip(&tick_text).map(|(t, words)| {
            div()
                .absolute()
                .right(px(10.))
                .top(relative(1. - scale.frac(*t)))
                .mt(px(-7.)) // scale: ok, centres the mark on its point
                .font_features(figures())
                .text_size(px(text::META))
                .text_color(look.muted)
                .whitespace_nowrap()
                .child(words.clone())
        }));
    let names = div()
        .relative()
        .flex_none()
        .w(px(end_w))
        .h(px(plot_h))
        .when(beside, |el| {
            let want: Vec<f32> = ends
                .iter()
                .map(|end| {
                    let frac = end.map_or(0., |(_, v)| scale.frac(v).clamp(0., 1.));
                    plot_h * (1. - frac)
                })
                .collect();
            let at = spread(&want, END_ROW, END_ROW / 2., plot_h - END_ROW / 2.);
            el.children(series.iter().enumerate().map(|(ix, s)| {
                div()
                    .absolute()
                    .left(px(6.))
                    .right_0()
                    .top(px(at[ix] - 10.))
                    .flex()
                    .opacity(reveal)
                    .child(key(ix, series.len(), &s.label, colors[ix], frame, &look))
            }))
        })
        .when_some(latest.zip(ends[0]), |el, (value, (_, v))| {
            el.child(
                div()
                    .absolute()
                    .left(px(10.))
                    .top(relative(1. - scale.frac(v)))
                    .mt(px(-9.)) // scale: ok, centres the mark on its point
                    .text_size(px(text::LABEL))
                    .font_semibold()
                    .font_features(figures())
                    .whitespace_nowrap()
                    .text_color(look.fg)
                    .opacity(reveal)
                    .child(value),
            )
        });
    // As many x labels as fit, evenly spread, always the first and the last.
    let across = (frame.width - axis_w - end_w).max(80.);
    let widest = x_labels.iter().map(|l| text_width(l)).fold(0., f32::max);
    let shown = thinned(n, across, widest.min(110.) * 0.93 + 12.);
    // What each may take of the axis, so a long one doesn't run into the next.
    let apart = shown
        .windows(2)
        .map(|w| across * (w[1] - w[0]) as f32 / (n - 1) as f32)
        .fold(across, f32::min);
    let middle = (apart - 8.).clamp(24., 160.);
    let edge = if shown.len() <= 2 {
        (across / 2. - 4.).min(160.)
    } else {
        // Its whole width stands on one side of its point, a middle one's half on each.
        (apart - middle / 2.).clamp(24., 160.)
    };
    let x_axis = h_flex()
        .child(div().w(px(axis_w)).flex_none())
        .child(
            div()
                .relative()
                .flex_1()
                .h(px(16.))
                .children(shown.iter().copied().map(|i| {
                    let frac = i as f32 / (n - 1) as f32;
                    let label = div()
                        .text_size(px(text::META))
                        .text_color(if frame.cursor == Some(i) {
                            look.fg
                        } else {
                            look.muted
                        })
                        .truncate()
                        .child(x_labels[i].clone());
                    if i == 0 {
                        div()
                            .absolute()
                            .top_0()
                            .left_0()
                            .max_w(px(edge))
                            .child(label)
                    } else if i == n - 1 {
                        div()
                            .absolute()
                            .top_0()
                            .right_0()
                            .max_w(px(edge))
                            .child(label)
                    } else {
                        centred_at(frac, middle).child(label)
                    }
                })),
        )
        .child(div().w(px(end_w)).flex_none());
    // One line says its unit with its latest value; without a name for the axis that's enough.
    let named = y_label.is_some_and(|l| !l.is_empty());
    let said = sign.is_some() || (latest_said && !named);
    let name = axis_name(y_label, unit.filter(|_| !said));
    let keyed = series.len() > 1 && !beside;
    v_flex()
        .id(frame.id("line", 0))
        .test_support()
        .w_full()
        .gap(px(8.))
        .when(keyed, |el| {
            el.child(legend(
                &series
                    .iter()
                    .zip(&colors)
                    .map(|(s, c)| (s.label.clone(), *c))
                    .collect::<Vec<_>>(),
                frame,
            ))
        })
        .when_some(name, |el, name| el.child(caption(name, &look)))
        .child(
            v_flex()
                // Room for the top figure, which is centred on its line.
                .pt(px(4.))
                .gap(px(8.))
                .child(h_flex().child(y_axis).child(plot).child(names))
                .child(x_axis),
        )
        .when_some(x_label.filter(|l| !l.is_empty()), |el, label| {
            el.child(caption(label.to_string(), &look).pl(px(axis_w)))
        })
        .into_any_element()
}

// ---------- donut ----------

/// The most parts a ring shows, one hue each (`palette::series`): past them, slivers and paler
/// repeats of the same hues are nothing an eye can match to a name.
const MOST_PARTS: usize = 6;

/// `parts` as the ring shows them, and how many its last one gathers (0: none). Of too many, the
/// largest and any with a tone keep their own; the table has them all.
fn ring_parts(parts: &[DonutPart]) -> (Vec<DonutPart>, usize) {
    if parts.len() <= MOST_PARTS {
        return (parts.to_vec(), 0);
    }
    let mut order: Vec<usize> = (0..parts.len()).collect();
    order.sort_by(|a, b| {
        let (a, b) = (&parts[*a], &parts[*b]);
        (b.tone.is_some().cmp(&a.tone.is_some())).then(b.value.total_cmp(&a.value))
    });
    let kept = &order[..MOST_PARTS - 1];
    let mut shown: Vec<DonutPart> = (0..parts.len())
        .filter(|i| kept.contains(i))
        .map(|i| parts[i].clone())
        .collect();
    let rest = parts.len() - shown.len();
    shown.push(DonutPart {
        label: t!("viz-others", count = rest),
        value: order[MOST_PARTS - 1..]
            .iter()
            .map(|i| parts[*i].value)
            .sum(),
        tone: Some(SemanticTone::Neutral),
    });
    (shown, rest)
}

pub(super) fn donut(
    parts: &[DonutPart],
    unit: Option<&str>,
    frame: &Frame,
    cx: &App,
) -> AnyElement {
    let look = frame.look.clone();
    let narrow = frame.narrow();
    let (parts, gathered) = ring_parts(parts);
    let mut colors = series_colors(parts.iter().map(|p| p.tone), cx);
    if let Some(rest) = colors.last_mut().filter(|_| gathered > 0) {
        *rest = look.gap.blend(rest.opacity(0.6));
    }
    let shown: Vec<f64> = parts
        .iter()
        .enumerate()
        .map(|(i, p)| {
            if frame.hidden.contains(&i) {
                0.
            } else {
                p.value
            }
        })
        .collect();
    let total: f64 = shown.iter().sum();
    let total = if total > 0. { total } else { 1. };
    // Parts already in percent are their own share: said once.
    let percent = unit == Some("%");
    let turns = slices(&shown);
    let d = if narrow { 152. } else { 184. };
    let thick = if narrow { 20. } else { 24. };
    let sweep = super::ease_out(frame.enter.min(1.) * 1.0);
    let hover = frame
        .hover
        .filter(|h| shown.get(*h).is_some_and(|v| *v > 0.));
    let lift = frame.lift;
    let paint = {
        let (turns, colors, track) = (turns.clone(), colors.clone(), look.grid);
        move |b: Bounds<Pixels>, _: (), window: &mut Window, _: &mut App| {
            let c = b.center();
            let outer = f32::from(b.size.width.min(b.size.height)) / 2. - 4.;
            let inner = outer - thick;
            // The faint full ring the parts sit on.
            ring(window, c, outer, inner, 0., TAU, track, 96);
            let alone = turns.iter().filter(|t| **t > 0.).count() < 2;
            let pad = if alone {
                0.
            } else {
                1. / ((outer + inner) / 2.)
            };
            let mut a = -FRAC_PI_2;
            for (i, turn) in turns.iter().enumerate() {
                if *turn <= 0. {
                    continue;
                }
                let span = turn * TAU * sweep;
                let (a0, a1) = (a + pad, a + span - pad);
                a += span;
                if a1 <= a0 {
                    continue;
                }
                let picked = hover == Some(i);
                let grow = if picked { 3. * lift } else { 0. };
                let alpha = match hover {
                    Some(h) if h != i => 1. - 0.6 * lift,
                    _ => 1.,
                };
                ring(
                    window,
                    c,
                    outer + grow,
                    inner,
                    a0,
                    a1,
                    colors[i].opacity(alpha),
                    96,
                );
            }
        }
    };
    let state = frame.state();
    let move_state = state.clone();
    let own = parts.len() - usize::from(gathered > 0);
    let largest = (0..own).max_by(|a, b| shown[*a].total_cmp(&shown[*b]));
    let center = match hover.or(largest.filter(|_| percent)) {
        Some(h) => (
            with_unit(format_number(parts[h].value), unit),
            parts[h].label.clone(),
            (!percent).then(|| share(shown[h], total)),
        ),
        None => (
            with_unit(format_number(shown.iter().sum()), unit),
            t!("viz-total"),
            None,
        ),
    };
    let chart = div()
        .id(frame.id("donutplot", 0))
        .relative()
        .flex_none()
        .size(px(d))
        .on_hover(move |hovered, _, cx| {
            if !hovered {
                Frame::set_hover(&state, None, cx);
            }
        })
        .child({
            // Which part is under the pointer: by its angle, within the ring.
            let turns = turns.clone();
            let bounds: Rc<Cell<Bounds<Pixels>>> = Rc::new(Cell::new(Bounds::default()));
            let b2 = bounds.clone();
            div()
                .absolute()
                .inset_0()
                .on_mouse_move(move |e: &MouseMoveEvent, _, cx| {
                    let b = b2.get();
                    let c = b.center();
                    let (dx, dy) = (f32::from(e.position.x - c.x), f32::from(e.position.y - c.y));
                    let r = dx.hypot(dy);
                    let outer = f32::from(b.size.width) / 2. - 4.;
                    if r > outer + 6. || r < outer - thick - 6. {
                        Frame::set_hover(&move_state, None, cx);
                        return;
                    }
                    let angle = (dy.atan2(dx) + FRAC_PI_2).rem_euclid(TAU) / TAU;
                    let mut acc = 0.;
                    let mut found = None;
                    for (i, turn) in turns.iter().enumerate() {
                        acc += turn;
                        if *turn > 0. && angle <= acc {
                            found = Some(i);
                            break;
                        }
                    }
                    Frame::set_hover(&move_state, found, cx);
                })
                .child(canvas(move |b, _, _| bounds.set(b), paint).size_full())
        })
        .child(
            v_flex()
                .absolute()
                .inset_0()
                .items_center()
                .justify_center()
                .gap(px(2.))
                .child(
                    div()
                        .text_size(px(figure_size(&center.0, text::LABEL)))
                        .max_w(px(d - thick * 2. - 8.))
                        .truncate()
                        .font_semibold()
                        .text_color(look.fg)
                        .child(center.0),
                )
                .child(
                    div()
                        .max_w(px(d - thick * 2. - 16.))
                        .truncate()
                        .text_size(px(text::META))
                        .text_color(look.muted)
                        .child(center.1),
                )
                .when_some(center.2, |el, share| {
                    el.child(
                        div()
                            .font_features(figures())
                            .text_size(px(text::META))
                            .text_color(look.muted)
                            .child(share),
                    )
                }),
        );
    let n = parts.len();
    // Near enough to the names to follow a row across, and wide enough for the longest of them.
    let widest = parts
        .iter()
        .map(|p| text_width(&p.label))
        .fold(0., f32::max)
        + 160.;
    let widest = widest.clamp(300., 480.);
    let rows = v_flex()
        .flex_1()
        .min_w(px(200.))
        .max_w(px(widest))
        .gap(px(2.))
        .children(parts.iter().enumerate().map(|(ix, part)| {
            let off = frame.hidden.contains(&ix);
            let share = if off {
                NONE.to_string()
            } else {
                share(shown[ix], total)
            };
            h_flex()
                .id(frame.id("part", ix))
                .test_support()
                .gap(px(8.))
                .h(px(26.))
                .px(px(8.))
                .rounded(px(fluent::control(radius::CONTROL)))
                .cursor_pointer()
                .when(hover == Some(ix), |el| el.bg(look.fg.opacity(0.05)))
                .on_hover(frame.on_hover(ix))
                .on_click(frame.toggle(ix, n))
                .opacity(if off {
                    0.45
                } else {
                    frame.presence(ix).max(0.5)
                })
                // scale: ok, a legend key
                .child(div().flex_none().size(px(9.)).rounded(px(2.5)).bg(if off {
                    look.muted.opacity(0.5)
                } else {
                    colors[ix]
                }))
                .child(
                    frame.named(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(text::LABEL))
                            .text_color(look.fg)
                            .when(off, |el| el.line_through()),
                        "partname",
                        ix,
                        &part.label,
                    ),
                )
                .child(
                    div()
                        .font_features(figures())
                        .font_medium()
                        .text_size(px(text::LABEL))
                        .text_color(look.fg)
                        .child(with_unit(format_number(part.value), unit)),
                )
                .when(!percent, |el| {
                    el.child(
                        div()
                            .w(px(38.))
                            .text_right()
                            .font_features(figures())
                            .text_size(px(text::LABEL))
                            .text_color(look.muted)
                            .child(share),
                    )
                })
        }));
    div()
        .id(frame.id("donut", 0))
        .test_support()
        .w_full()
        .child(
            h_flex()
                .w_full()
                .flex_wrap()
                .items_center()
                .gap(px(if narrow { 16. } else { 32. }))
                .when(narrow, |el| el.justify_center())
                .child(chart)
                .child(rows),
        )
        .into_any_element()
}

/// An annular sector from angle `a0` to `a1` (radians, clockwise from three o'clock).
fn ring(
    window: &mut Window,
    c: Point<Pixels>,
    outer: f32,
    inner: f32,
    a0: f32,
    a1: f32,
    color: Hsla,
    steps: usize,
) {
    if color.a <= 0. {
        return;
    }
    let n = (((a1 - a0) / TAU) * steps as f32).ceil().max(2.) as usize;
    let at = |r: f32, a: f32| point(c.x + px(r * a.cos()), c.y + px(r * a.sin()));
    let mut pts: Vec<Point<Pixels>> = (0..=n)
        .map(|i| at(outer, a0 + (a1 - a0) * i as f32 / n as f32))
        .collect();
    pts.extend(
        (0..=n)
            .rev()
            .map(|i| at(inner, a0 + (a1 - a0) * i as f32 / n as f32)),
    );
    let mut path = PathBuilder::fill();
    path.add_polygon(&pts, true);
    if let Ok(p) = path.build() {
        window.paint_path(p, color);
    }
}

// ---------- stats ----------

/// A delta's direction from its sign: +1 up, -1 down, 0 flat or unsigned.
fn direction(delta: &str) -> i8 {
    match delta.trim_start().chars().next() {
        Some('+' | '↑' | '▲') => 1,
        Some('-' | '−' | '–' | '↓' | '▼') => -1,
        _ => 0,
    }
}

pub(super) fn sparkline(
    values: Vec<f64>,
    line: Hsla,
    accent: Hsla,
    gap: Hsla,
    reveal: f32,
) -> Canvas<()> {
    canvas(
        |_, _, _| {},
        move |b, _, window, _| {
            let n = values.len();
            let (lo, hi) = values
                .iter()
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| {
                    (lo.min(*v), hi.max(*v))
                });
            let span = hi - lo;
            let inner = Bounds::new(
                b.origin + point(px(3.), px(3.)),
                size(b.size.width - px(6.), b.size.height - px(6.)),
            );
            let at = |i: usize, v: f64| {
                let y = if hi > lo {
                    1. - ((v - lo) / span) as f32
                } else {
                    0.5
                };
                point(
                    inner.origin.x + inner.size.width * (i as f32 / (n - 1).max(1) as f32),
                    inner.origin.y + inner.size.height * y,
                )
            };
            let pts: Vec<Point<Pixels>> =
                values.iter().enumerate().map(|(i, v)| at(i, *v)).collect();
            let clip = Bounds::new(b.origin, size(b.size.width * reveal, b.size.height));
            window.with_content_mask(Some(ContentMask { bounds: clip }), |window| {
                if let Ok(p) = under(&pts, b.origin.y + b.size.height).build() {
                    window.paint_path(p, accent.opacity(0.12));
                }
                let mut stroke = PathBuilder::stroke(px(1.5));
                trace(&mut stroke, &pts);
                if let Ok(p) = stroke.build() {
                    window.paint_path(p, line);
                }
            });
            if reveal >= 1. {
                dot(window, pts[n - 1], px(4.), gap);
                dot(window, pts[n - 1], px(2.5), accent);
            }
        },
    )
}

/// The most columns `n` tiles stand in when `most` fit, so the last row is full, or as near to it
/// as they come.
fn tile_columns(n: usize, most: usize) -> usize {
    let most = most.max(1);
    if n <= most {
        return n.max(1);
    }
    (1..=most)
        .rev()
        .filter(|c| *c > 1 || most == 1)
        .min_by_key(|c| (c - n % c) % c)
        .unwrap_or(1)
}

pub(super) fn stats(tiles: &[StatTile], frame: &Frame, cx: &App) -> AnyElement {
    let look = frame.look.clone();
    let n = tiles.len();
    let least = if frame.narrow() { 140. } else { 164. };
    let cols = tile_columns(n, ((frame.width + 8.) / (least + 8.)) as usize);
    let trends = tiles.iter().any(|t| t.trend.is_some());
    // What a tile's words have to stand in.
    let inside = (frame.width + 8.) / cols as f32 - 8. - 28.;
    // One size for every figure that fits its tile on a line; a longer one is smaller, and smaller
    // again where its longest word would break inside.
    let sized = |value: &str| {
        let fits = |wide: f32, size: f32| wide * size / text::LABEL * 1.06 <= inside;
        let longest = value.split_whitespace().map(text_width).fold(0., f32::max);
        if fits(text_width(value), text::DISPLAY_S) {
            text::DISPLAY_S
        } else if fits(longest, text::HEADING) {
            text::HEADING
        } else {
            text::LABEL
        }
    };
    div()
        .id(frame.id("stats", 0))
        .test_support()
        .w_full()
        .grid()
        .grid_cols(cols as u16)
        .gap(px(8.))
        .children(tiles.iter().enumerate().map(|(ix, tile)| {
            let dir = tile.delta.as_deref().map(direction).unwrap_or(0);
            let status = match tile.tone {
                Some(t) => tone(Some(t), cx),
                None => look.muted,
            };
            let line = match tile.tone {
                Some(SemanticTone::Neutral) | None => tone(None, cx),
                Some(t) => tone(Some(t), cx),
            };
            let arrive = frame.arrive(ix, n);
            let hovered = frame.hover == Some(ix);
            let size = sized(&tile.value);
            v_flex()
                .id(frame.id("stat", ix))
                .test_support()
                .min_w_0()
                .justify_between()
                .overflow_hidden()
                .rounded(px(fluent::surface(radius::BUTTON)))
                .bg(look.fg.opacity(if hovered { 0.055 } else { 0.035 }))
                .on_hover(frame.on_hover(ix))
                .opacity(0.25 + 0.75 * arrive)
                .child(
                    v_flex()
                        .gap(px(4.))
                        .px(px(12.))
                        .pt(px(12.))
                        .pb(px(12.))
                        .child(
                            frame.named(
                                div()
                                    .line_clamp(2)
                                    .text_size(px(text::LABEL))
                                    .line_height(relative(1.35))
                                    .text_color(look.muted),
                                "statname",
                                ix,
                                &tile.label,
                            ),
                        )
                        .child(
                            h_flex()
                                .flex_wrap()
                                .items_baseline()
                                .gap_x(px(8.))
                                .gap_y(px(2.))
                                .child(
                                    frame.named(
                                        div()
                                            // Words, or a long figure: smaller, and on as many
                                            // lines as it takes.
                                            .text_size(px(size))
                                            .max_w_full()
                                            .font_semibold()
                                            .font_features(figures())
                                            .line_height(relative(1.25))
                                            .text_color(look.fg),
                                        "statvalue",
                                        ix,
                                        &tile.value,
                                    ),
                                )
                                .when_some(tile.delta.clone(), |el, delta| {
                                    el.child(
                                        div()
                                            .relative()
                                            .flex()
                                            .min_w_0()
                                            .max_w_full()
                                            .text_color(status)
                                            .when(dir != 0, |el| {
                                                el.pl(px(12.)).child(
                                                    Icon::new(if dir > 0 {
                                                        Lucide::ArrowUpRight
                                                    } else {
                                                        Lucide::ArrowDownRight
                                                    })
                                                    .absolute()
                                                    .left_0()
                                                    .bottom(px(size * 0.27 - 2.))
                                                    .size(px(12.))
                                                    .text_color(status),
                                                )
                                            })
                                            .child(
                                                div()
                                                    .text_size(px(text::LABEL))
                                                    // Boxes line up by their bottoms: this tall,
                                                    // its words stand on the figure's baseline.
                                                    .line_height(px(
                                                        size * 0.54 + text::LABEL * 0.71
                                                    ))
                                                    .font_medium()
                                                    .font_features(figures())
                                                    .min_w_0()
                                                    .truncate()
                                                    .child(delta),
                                            ),
                                    )
                                }),
                        ),
                )
                // Every tile in a row with a trend in it keeps the room, so the figures line up.
                .when(trends, |el| {
                    el.child(div().h(px(44.)).px(px(12.)).pb(px(12.)).when_some(
                        tile.trend.clone(),
                        |el, trend| {
                            el.child(sparkline(trend, line, line, look.gap, arrive).size_full())
                        },
                    ))
                })
        }))
        .into_any_element()
}

// ---------- table ----------

/// The room either side of a cell's words.
const EDGE: f32 = 10.;

pub(super) fn table_view(
    columns: &[String],
    rows: &[(Vec<TableCell>, Option<SemanticTone>)],
    frame: &Frame,
    part: &str,
    cx: &App,
) -> AnyElement {
    let look = frame.look.clone();
    let numeric: Vec<bool> = (0..columns.len()).map(|c| rows.iter().any(|r| matches!(r.0.get(c), Some(TableCell::Number(_)))) && rows.iter().all(|r| !matches!(r.0.get(c), Some(TableCell::Text(t)) if !t.is_empty() && t != NONE))).collect();
    // Columns share the width by what they hold (a long name column, short figures), and the
    // table scrolls sideways rather than wrapping a number.
    let widths: Vec<f32> = (0..columns.len())
        .map(|c| {
            let longest = rows
                .iter()
                .map(|r| match r.0.get(c) {
                    Some(TableCell::Number(n)) => super::format_exact(*n).chars().count(),
                    Some(TableCell::Text(t)) => t.chars().count().min(28),
                    None => 0,
                })
                .chain(std::iter::once(columns[c].chars().count().min(20)))
                .max()
                .unwrap_or(4);
            (longest as f32 * 7.2 + 24.).clamp(56., 240.)
        })
        .collect();
    let min_w = px(widths.iter().sum::<f32>() + 8.);
    let cell = |c: usize, el: Div| {
        // Words after a column of figures stand clear of them: one ends where the other starts.
        let after_figures = c > 0 && numeric[c - 1] && !numeric[c];
        let el = el
            .min_w_0()
            .px(px(EDGE))
            .when(after_figures, |el| el.pl(px(EDGE * 2.4))); // scale: ok, figures stand clear of the words after them
        let el = el
            .flex_grow(widths[c])
            .flex_shrink(1.)
            .flex_basis(relative(0.));
        if numeric[c] { el.text_right() } else { el }
    };
    let header = h_flex()
        .w_full()
        .pb(px(8.))
        .items_end()
        .border_b_1()
        .border_color(look.hairline)
        .children(columns.iter().enumerate().map(|(c, name)| {
            frame.named(
                cell(c, div())
                    .line_clamp(3)
                    .text_size(px(text::META))
                    .font_medium()
                    .text_color(look.muted),
                &format!("{part}head"),
                c,
                name,
            )
        }));
    // Headings that are all blank take no row.
    let headed = columns.iter().any(|name| !name.trim().is_empty());
    let body = rows.iter().enumerate().map(|(ix, (cells, row_tone))| {
        let tint = row_tone.map(|t| tone(Some(t), cx));
        h_flex()
            .id(frame.id(&format!("{part}row"), ix))
            .relative()
            .w_full()
            .py(px(8.))
            .items_start()
            .when(ix + 1 < rows.len(), |el| {
                el.border_b_1().border_color(look.grid)
            })
            .hover(|s| s.bg(look.fg.opacity(0.035)))
            .when_some(tint, |el, t| el.bg(t.opacity(0.1)))
            .children(cells.iter().enumerate().map(|(c, value)| {
                let text = match value {
                    // A table is where the exact figure lives: grouped, never abbreviated.
                    TableCell::Number(n) => super::format_exact(*n),
                    TableCell::Text(t) => t.clone(),
                };
                let el = cell(c, div())
                    .text_size(px(text::LABEL))
                    .line_height(px(17.))
                    .when(c == 0, |el| el.font_medium())
                    .text_color(if c == 0 {
                        look.fg
                    } else {
                        look.fg.opacity(0.86)
                    })
                    .when(matches!(value, TableCell::Number(_)), |el| {
                        el.whitespace_nowrap().font_features(figures())
                    });
                frame.named(el, &format!("{part}cell{c}"), ix, &text)
            }))
    });
    // Wider than the column: it scrolls sideways, and a fade at the edge says so.
    let overflows = f32::from(min_w) > frame.width + EDGE * 2.;
    let fade = look.gap;
    div()
        .relative()
        // The words of the first column stand under the title; the rows' shading reaches past them.
        .mx(px(-EDGE))
        .child(
            div()
                .id(frame.id(part, 0))
                .test_support()
                .w_full()
                .overflow_x_scroll()
                .child(
                    div()
                        .min_w(min_w)
                        .when(headed, |el| el.child(header))
                        .child(
                            // Past a screenful or two it scrolls in place, under its headings.
                            v_flex()
                                .id(frame.id(&format!("{part}body"), 0))
                                .w_full()
                                .when(rows.len() > 100, |el| el.h(px(TALL)).overflow_y_scroll())
                                .children(body),
                        ),
                ),
        )
        .when(overflows, |el| {
            el.child(
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .right_0()
                    .w(px(28.))
                    .bg(linear_gradient(
                        90.,
                        linear_color_stop(fade.opacity(0.), 0.),
                        linear_color_stop(fade.opacity(0.9), 1.),
                    )),
            )
        })
        .into_any_element()
}

// ---------- heatmap ----------

/// White or black, whichever reads better on `ground` (an opaque colour): never under 4.5:1.
pub(super) fn ink_on(ground: Hsla) -> Hsla {
    let c = ground.to_rgb();
    let channel = |v: f32| {
        if v <= 0.03928 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    let light = 0.2126 * channel(c.r) + 0.7152 * channel(c.g) + 0.0722 * channel(c.b);
    // Where white and black on it are equally far off.
    if light < 0.179 {
        gpui_kit::white()
    } else {
        gpui_kit::black()
    }
}

/// Between two cells of a heatmap, and the narrowest a cell gets.
const CELL_GAP: f32 = 4.;
const CELL_MIN: f32 = 14.;

pub(super) fn heatmap(
    x_labels: &[String],
    y_labels: &[String],
    values: &[Vec<Option<f64>>],
    unit: Option<&str>,
    frame: &Frame,
    cx: &App,
) -> AnyElement {
    let look = frame.look.clone();
    let (min, max) = values
        .iter()
        .flatten()
        .flatten()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| {
            (lo.min(*v), hi.max(*v))
        });
    let (min, max) = if min <= max { (min, max) } else { (0., 0.) };
    let read = |value: Option<f64>| match value {
        Some(value) => with_unit(format_number(value), unit),
        None => NONE.to_string(),
    };
    // Values on both sides of zero diverge from it (two hues, nothing at zero); otherwise one
    // hue, light to dark.
    let diverging = min < 0. && max > 0.;
    let reach = min.abs().max(max.abs());
    let span = if max > min { max - min } else { 1. };
    let (pos, neg) = (crate::palette::sky(cx), crate::palette::red(cx));
    let paint = move |v: f64| -> (Hsla, f32) {
        if diverging {
            let s = (v.abs() / reach) as f32;
            (if v < 0. { neg } else { pos }, s)
        } else {
            (pos, ((v - min) / span) as f32)
        }
    };
    let label_w = (y_labels.iter().map(|l| text_width(l)).fold(0., f32::max) + 14.)
        .clamp(28., if frame.narrow() { 76. } else { 150. });
    let cols = x_labels.len().max(1);
    // Cells keep a size that can be told apart and pointed at: past it the grid scrolls sideways.
    let cell_w = ((frame.width - label_w) / cols as f32 - CELL_GAP).max(CELL_MIN);
    let every = (40. / (cell_w + CELL_GAP)).ceil().max(1.) as usize;
    let numbers = cell_w >= 40.;
    let hovered = frame.hover.map(|h| (h / cols, h % cols));
    let header = h_flex()
        .gap(px(CELL_GAP))
        .child(div().w(px(label_w)).flex_none())
        // Where not every column has room for its name, each takes the columns it skips.
        .children(
            x_labels
                .iter()
                .enumerate()
                .step_by(every)
                .map(|(c, label)| {
                    let el = if every > 1 {
                        let over = every.min(cols - c) as f32;
                        div()
                            .flex_none()
                            .w(px(over * (cell_w + CELL_GAP) - CELL_GAP))
                    } else {
                        div().flex_1().min_w(px(CELL_MIN)).text_center()
                    };
                    let el = el.truncate().text_size(px(text::META)).text_color(
                        if hovered.is_some_and(|h| h.1 == c) {
                            look.fg
                        } else {
                            look.muted
                        },
                    );
                    frame.named(el, "xname", c, label)
                }),
        );
    let rows = values.iter().enumerate().map(|(r, row)| {
        let label = y_labels.get(r).cloned().unwrap_or_default();
        h_flex()
            .gap(px(CELL_GAP))
            .child(
                frame.named(
                    div()
                        .w(px(label_w))
                        .flex_none()
                        .pr_2()
                        .truncate()
                        .text_size(px(text::META))
                        .text_color(if hovered.is_some_and(|h| h.0 == r) {
                            look.fg
                        } else {
                            look.muted
                        }),
                    "yname",
                    r,
                    &label,
                ),
            )
            .children(row.iter().enumerate().map(|(c, v)| {
                let (color, strength) = v.map_or((look.gap, 0.), paint);
                let ix = r * cols + c;
                let arrive = frame.arrive(c, cols);
                let tip = format!(
                    "{} · {}: {}",
                    label,
                    x_labels.get(c).map(String::as_str).unwrap_or(""),
                    if v.is_some() {
                        read(*v)
                    } else {
                        t!("viz-no-value").into()
                    }
                );
                let alpha = (0.07 + strength.clamp(0., 1.) * 0.85) * arrive;
                let ink = ink_on(look.gap.blend(color.opacity(alpha)));
                // An outline of its own box would make its column wider than the rest.
                let outline = if frame.hover == Some(ix) {
                    Some(div().border_color(look.fg.opacity(0.7)))
                } else if v.is_none() {
                    Some(div().border_dashed().border_color(look.hairline))
                } else {
                    None
                };
                div()
                    .id(frame.id("cell", ix))
                    .test_support()
                    .relative()
                    .flex_1()
                    .min_w(px(CELL_MIN))
                    .h(px(28.))
                    .rounded(px(radius::TAG))
                    // A cell with no value is a gap, not the palest colour.
                    .when(v.is_some(), |el| el.bg(color.opacity(alpha)))
                    .children(
                        outline
                            .map(|el| el.absolute().inset_0().border_1().rounded(px(radius::TAG))),
                    )
                    .when_some(v.filter(|_| numbers), |el, v| {
                        el.flex()
                            .items_center()
                            .justify_center()
                            .font_features(figures())
                            .text_size(px(text::LABEL))
                            .text_color(ink)
                            .child(format_number(v))
                    })
                    .on_hover(frame.on_hover(ix))
                    .tip(tip.clone())
            }))
    });
    let ramp = |w: f32, from: Hsla, to: Hsla| {
        div().w(px(w)).h(px(6.)).rounded_full().bg(linear_gradient(
            90.,
            linear_color_stop(from, 0.),
            linear_color_stop(to, 1.),
        ))
    };
    let (faint, full) = (0.07, 0.92);
    let scale = h_flex()
        .gap(px(8.))
        .pl(px(label_w + CELL_GAP))
        .font_features(figures())
        .text_size(px(text::META))
        .text_color(look.muted)
        .child(read(Some(if diverging { -reach } else { min })))
        .map(|el| {
            let up = |w: f32| ramp(w, pos.opacity(faint), pos.opacity(full));
            if diverging {
                // Each side fades to zero by itself: blended across it, two hues make a third.
                el.child(ramp(56., neg.opacity(full), neg.opacity(faint)))
                    .child("0")
                    .child(up(56.))
            } else {
                el.child(up(112.))
            }
        })
        .child(read(Some(if diverging { reach } else { max })));
    v_flex()
        .id(frame.id("heatmap", 0))
        .test_support()
        .w_full()
        .gap(px(8.))
        .child(
            div()
                .id(frame.id("heatscroll", 0))
                .w_full()
                .overflow_x_scroll()
                .child(
                    v_flex()
                        .min_w(px(label_w + cols as f32 * (CELL_MIN + CELL_GAP)))
                        .gap(px(CELL_GAP))
                        .child(header)
                        .child(
                            v_flex()
                                .id(frame.id("heatrows", 0))
                                .gap(px(CELL_GAP))
                                .when(values.len() > 60, |el| el.h(px(TALL)).overflow_y_scroll())
                                .children(rows),
                        ),
                ),
        )
        .child(scale)
        .into_any_element()
}

// ---------- treemap ----------

pub(super) fn treemap(
    items: &[TreemapItem],
    unit: Option<&str>,
    frame: &Frame,
    cx: &App,
) -> AnyElement {
    let look = frame.look.clone();
    let w = frame.width.max(120.);
    let h = if frame.narrow() {
        220.
    } else {
        (w * 0.42).clamp(220., 320.)
    };
    let tiles = squarify(
        &items.iter().map(|i| i.weight).collect::<Vec<_>>(),
        Rect { x: 0., y: 0., w, h },
    );
    let total: f64 = items.iter().map(|i| i.weight).sum();
    let max = items
        .iter()
        .map(|i| i.weight)
        .fold(f64::from_bits(1), f64::max);
    let mut by_weight: Vec<usize> = (0..items.len()).collect();
    by_weight.sort_by(|a, b| items[*b].weight.total_cmp(&items[*a].weight));
    let n = items.len();
    let colors = marks(items.iter().map(|i| i.tone), cx);
    let value = |item: &TreemapItem| with_unit(format_number(item.weight), unit);
    // A tile holds its name when enough of it can be read there, cut short in a small one, and
    // what it weighs too where it's tall enough for both.
    let named: Vec<bool> = items
        .iter()
        .zip(&tiles)
        .map(|(item, r)| {
            let all = r.h > 26. && r.w - 19. >= text_width(&item.label).min(64.);
            let weighed = r.h <= 49. || r.w - 19. >= text_width(&value(item));
            weighed && (all || (r.h >= 40. && r.w >= 56.))
        })
        .collect();
    // The rest are named under the picture, largest first: nothing is only in a tooltip.
    let rest: Vec<usize> = by_weight.iter().copied().filter(|i| !named[*i]).collect();
    let picture = div()
        .relative()
        .w_full()
        .h(px(h))
        .children(items.iter().enumerate().map(|(ix, item)| {
            let r = tiles[ix];
            let rank = by_weight.iter().position(|i| *i == ix).unwrap_or(0);
            let arrive = frame.arrive(rank, n);
            let hovered = frame.hover == Some(ix);
            // Stepped by weight: the largest is the strongest.
            let least = if look.dark { 0.34 } else { 0.46 };
            let strength = least + 0.26 * (item.weight / max).sqrt() as f32;
            let strength = if hovered { strength + 0.1 } else { strength };
            let ground = look.gap.blend(colors[ix].opacity(strength * arrive));
            let ink = ink_on(ground);
            let share = share(item.weight, total);
            let th = r.h - 3.;
            let two = th > 62. && text_width(&item.label) > r.w - 19.;
            let tip = format!(
                "{} · {} · {share}",
                frame
                    .whole(&item.label)
                    .unwrap_or_else(|| item.label.clone()),
                value(item),
            );
            div()
                .absolute()
                .left(relative(r.x / w))
                .top(relative(r.y / h))
                .w(relative(r.w / w))
                .h(relative(r.h / h))
                .child(
                    div()
                        .id(frame.id("tile", ix))
                        .test_support()
                        .absolute()
                        .inset(px(1.))
                        .rounded(px(radius::TAG))
                        .bg(ground)
                        .opacity(frame.presence(ix).max(0.6))
                        .overflow_hidden()
                        .on_hover(frame.on_hover(ix))
                        .tip(tip)
                        .when(named[ix], |el| {
                            el.child(
                                v_flex()
                                    .px(px(8.))
                                    .py(px(if th > 40. { 6. } else { 4. })) // scale: ok, by the tile's height
                                    .opacity(arrive)
                                    .child(
                                        div()
                                            .w_full()
                                            .when(two, |el| el.line_clamp(2))
                                            .when(!two, |el| el.truncate())
                                            .text_size(px(text::LABEL))
                                            .font_medium()
                                            .line_height(px(16.))
                                            .text_color(ink)
                                            .child(item.label.clone()),
                                    )
                                    .when(th > if two { 62. } else { 46. }, |el| {
                                        el.child(
                                            h_flex()
                                                .gap(px(6.))
                                                .font_features(figures())
                                                .text_size(px(text::LABEL))
                                                .line_height(px(16.))
                                                .text_color(ink.opacity(0.84))
                                                .child(div().truncate().child(value(item)))
                                                .when(r.w > 116. && unit != Some("%"), |el| {
                                                    el.child(share.clone())
                                                }),
                                        )
                                    }),
                            )
                        }),
                )
        }));
    v_flex()
        .id(frame.id("treemap", 0))
        .test_support()
        .w_full()
        .gap(px(8.))
        .child(picture)
        .when(!rest.is_empty(), |el| {
            const SAID: usize = 8;
            let more = rest.len().saturating_sub(SAID);
            el.child(
                h_flex()
                    .flex_wrap()
                    .gap_x(px(12.))
                    .gap_y(px(4.))
                    .text_size(px(text::META))
                    .text_color(look.muted)
                    .children(rest.iter().take(SAID).map(|ix| {
                        h_flex()
                            .id(frame.id("tilekey", *ix))
                            .test_support()
                            .max_w_full()
                            .gap(px(6.))
                            .on_hover(frame.on_hover(*ix))
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .text_color(look.fg.opacity(0.86))
                                    .child(items[*ix].label.clone()),
                            )
                            .child(div().flex_none().child(value(&items[*ix])))
                    }))
                    .when(more > 0, |el| el.child(t!("viz-and-more", count = more))),
            )
        })
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::{ink_on, ring_parts, share, thinned, tile_columns};
    use trek_core::visualization::{DonutPart, SemanticTone};

    #[test]
    fn a_ring_gathers_what_is_too_many_to_tell_apart() {
        let part = |i: usize, tone| DonutPart {
            label: format!("p{i}"),
            value: i as f64,
            tone,
        };
        let six: Vec<_> = (1..=6).map(|i| part(i, None)).collect();
        assert_eq!(ring_parts(&six), (six.clone(), 0));
        let mut many: Vec<_> = (1..=10).map(|i| part(i, None)).collect();
        // The smallest has a tone, so it's one the answer is about.
        many[0].tone = Some(SemanticTone::Negative);
        let (shown, gathered) = ring_parts(&many);
        let names: Vec<&str> = shown.iter().map(|p| p.label.as_str()).collect();
        assert_eq!(names, ["p1", "p7", "p8", "p9", "p10", "5 others"]);
        assert_eq!(gathered, 5);
        assert_eq!(shown[5].value, 2. + 3. + 4. + 5. + 6.);
    }

    #[test]
    fn ink_reads_on_every_ground() {
        for (ground, white) in [(0x000000, true), (0x2B6CC4, true), (0x5AA9FF, false)] {
            let ink = ink_on(gpui_kit::rgb(ground).into());
            assert_eq!(ink == gpui_kit::white(), white, "{ground:06X}");
        }
    }

    #[test]
    fn names_along_an_axis_never_meet() {
        assert_eq!(thinned(2, 100., 60.), [0, 1]);
        assert_eq!(thinned(7, 700., 60.), [0, 1, 2, 3, 4, 5, 6]);
        assert_eq!(thinned(8, 100., 45.), [0, 7]);
        assert_eq!(thinned(12, 200., 60.), [0, 5, 11]);
        assert_eq!(thinned(1, 200., 60.), [0]);
        for n in 2..60 {
            for across in [80., 200., 640.] {
                let shown = thinned(n, across, 50.);
                assert_eq!((shown[0], shown[shown.len() - 1]), (0, n - 1));
                let step = across / (n - 1) as f32;
                assert!(
                    shown.len() == 2
                        || shown.windows(2).all(|w| step * (w[1] - w[0]) as f32 >= 50.),
                    "{n} in {across}: {shown:?}"
                );
            }
        }
    }

    #[test]
    fn a_share_never_reads_as_nothing_or_as_everything() {
        assert_eq!(share(0., 10.), "0%");
        assert_eq!(share(3., 4196.), "<1%");
        assert_eq!(share(4181., 4196.), ">99%");
        assert_eq!(share(10., 10.), "100%");
        assert_eq!(share(1., 3.), "33%");
    }

    #[test]
    fn tiles_fill_their_last_row_where_they_can() {
        assert_eq!(tile_columns(1, 5), 1);
        assert_eq!(tile_columns(4, 5), 4);
        assert_eq!(tile_columns(4, 3), 2);
        assert_eq!(tile_columns(6, 5), 3);
        assert_eq!(tile_columns(5, 4), 3);
        assert_eq!(tile_columns(7, 4), 4);
        assert_eq!(tile_columns(3, 1), 1);
        assert_eq!(tile_columns(3, 0), 1);
    }
}
