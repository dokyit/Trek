//! Diagrams of structure rather than values: timelines, flows and layer stacks.

use super::charts::{dot, hline, names_share, text_width, vline};
use super::layout::{LineWords, Scale, flow_layout, on_lines, pack, spread};
use super::{
    Frame, format_number, format_tick, marks as mark_colors, series_colors, tone, with_unit,
};
use crate::context_popover::figures;
use crate::fluent;
use crate::scale::{radius, text};
use crate::ui::Tip as _;
use gpui_kit::component::{StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::cell::RefCell;
use std::rc::Rc;
use trek_core::visualization::{FlowEdge, FlowNode, Layer, TimePoint, TimelineEvent};

// ---------- timeline ----------

/// Where an event starts and ends on the axis, and whether it is a milestone (no end).
fn span(event: &TimelineEvent, ticks: Option<&[String]>) -> (f64, f64, bool) {
    let at = |p: &TimePoint| match p {
        TimePoint::Number(n) => *n,
        TimePoint::Tick(t) => ticks
            .and_then(|ts| ts.iter().position(|x| x == t))
            .unwrap_or(0) as f64,
    };
    let start = at(&event.start);
    match (&event.end, ticks) {
        (None, Some(_)) => (start + 0.5, start + 0.5, true),
        (None, None) => (start, start, true),
        // A tick names a whole slot: Oct to Nov runs to the end of November.
        (Some(end), Some(_)) => (start, at(end) + 1., false),
        (Some(end), None) => (start, at(end), false),
    }
}

/// Where an event's words stand: on its bar when they fit there, else beside it.
#[derive(Clone, Copy, PartialEq)]
enum Words {
    Inside,
    After,
    Before,
    Nowhere,
}

const EVENT_ROW: f32 = 30.;
/// An event's bar in it.
const BAR: f32 = 20.;
/// What a bar this wide has for words inside it.
fn end_room(bar: f32) -> f32 {
    (bar - 14.).max(0.)
}
/// The widest a name on the axis may be.
const AXIS_NAME: f32 = 84.;

pub(super) fn timeline(
    events: &[TimelineEvent],
    ticks: Option<&[String]>,
    unit: Option<&str>,
    frame: &Frame,
    cx: &App,
) -> AnyElement {
    let look = frame.look.clone();
    let narrow = frame.narrow();
    let spans: Vec<(f64, f64, bool)> = events.iter().map(|e| span(e, ticks)).collect();
    // The axis: the ticks' slots, or a nice scale over the numbers.
    let (lo, hi, mut marks): (f64, f64, Vec<(f64, String, f64)>) = match ticks {
        Some(ts) => (
            0.,
            ts.len() as f64,
            ts.iter()
                .enumerate()
                .map(|(i, t)| (i as f64 + 0.5, t.clone(), i as f64))
                .collect(),
        ),
        None => {
            let min = spans.iter().map(|s| s.0).fold(f64::INFINITY, f64::min);
            let max = spans.iter().map(|s| s.1).fold(f64::NEG_INFINITY, f64::max);
            let scale = Scale::nice(min, max, if narrow { 4 } else { 6 });
            (
                scale.lo,
                scale.hi,
                scale
                    .ticks()
                    .into_iter()
                    .map(|t| (t, with_unit(format_tick(t, scale.step), unit), t))
                    .collect(),
            )
        }
    };
    let frac = move |v: f64| {
        if hi > lo {
            ((v - lo) / (hi - lo)) as f32
        } else {
            0.
        }
    };
    let laned = events.iter().any(|e| e.lane.is_some());
    // The names down the side take what they need, up to a share of the width.
    let longest = events
        .iter()
        .map(|e| {
            text_width(if laned {
                e.lane.as_deref().unwrap_or("Other")
            } else {
                &e.label
            })
        })
        .fold(0., f32::max);
    let label_w = (longest + 18.).clamp(48., (frame.width * names_share(frame)).clamp(72., 220.));
    // As many names along the axis as have room, the rest left out evenly.
    let widest = marks.iter().map(|m| m.1.chars().count()).max().unwrap_or(0);
    let widest = (widest as f32 * 6.8).min(AXIS_NAME) + 8.;
    let track = (frame.width - label_w).max(80.);
    // Numbers stand on their lines, the first and last inside the chart, half a width nearer.
    let across = match ticks {
        Some(ts) => ts.len() as f32 * widest,
        None => marks.len().saturating_sub(1) as f32 * widest * 1.5,
    };
    let every = ((across / track).ceil() as usize).max(1);
    marks = marks.into_iter().step_by(every).collect();
    let lanes: Vec<String> = events
        .iter()
        .filter_map(|e| e.lane.clone().filter(|lane| !lane.is_empty()))
        .fold(Vec::new(), |mut acc, l| {
            if !acc.contains(&l) {
                acc.push(l);
            }
            acc
        });
    // What's written by each event: its name in a lane, how long it took on a row of its own.
    let words: Vec<String> = events
        .iter()
        .zip(&spans)
        .map(|(e, (start, end, milestone))| {
            if laned {
                e.label.clone()
            } else if ticks.is_some() {
                String::new()
            } else if *milestone {
                with_unit(format_number(*start), unit)
            } else {
                with_unit(format_number(end - start), unit)
            }
        })
        .collect();
    let places: Vec<(Words, f32)> = words
        .iter()
        .zip(&spans)
        .map(|(words, (start, end, milestone))| {
            if words.is_empty() {
                return (Words::Nowhere, 0.);
            }
            let need = text_width(words) * 0.95 + 10.;
            let (s, e) = (frac(*start) * track, frac(*end) * track);
            let e = if *milestone { e + 7. } else { e };
            let place = if laned && !milestone && need + 6. <= e - s {
                Words::Inside
            } else if e + need <= track {
                Words::After
            } else if s - need >= 0. {
                Words::Before
            } else if !laned {
                Words::Nowhere
            } else {
                // Longer than the room on either side: cut short on the wider.
                let (room, place) = if track - e >= s {
                    (track - e, Words::After)
                } else {
                    (s, Words::Before)
                };
                // A point has no inside to write in.
                if *milestone || room > (track / 4.).max(end_room(e - s)) {
                    return (place, room.min(need));
                }
                Words::Inside
            };
            (place, need)
        })
        .collect();
    // Rows: one per event, or per lane with its events packed into as few rows as fit.
    let mut rows: Vec<(Option<String>, Vec<usize>)> = Vec::new();
    if laned {
        let mut lane_names = lanes.clone();
        if events
            .iter()
            .any(|e| e.lane.as_deref().unwrap_or_default().is_empty())
        {
            lane_names.push(String::new());
        }
        for lane in lane_names {
            let members: Vec<usize> = (0..events.len())
                .filter(|i| events[*i].lane.clone().unwrap_or_default() == lane)
                .collect();
            // Touching spans share a row, with room for the words beside each.
            let packed = pack(
                &members
                    .iter()
                    .map(|i| {
                        let (start, end, milestone) = spans[*i];
                        let point = if milestone { 7. } else { 0. };
                        let (place, need) = places[*i];
                        let before = if place == Words::Before { need } else { 0. };
                        let after = if place == Words::After { need } else { 0. };
                        (
                            (frac(start) * track - point - before) as f64,
                            (frac(end) * track + point + after) as f64,
                        )
                    })
                    .collect::<Vec<_>>(),
                -0.5,
            );
            let count = packed.iter().max().map_or(0, |m| m + 1);
            for r in 0..count {
                let row: Vec<usize> = members
                    .iter()
                    .zip(&packed)
                    .filter(|(_, p)| **p == r)
                    .map(|(i, _)| *i)
                    .collect();
                rows.push((
                    if r == 0 {
                        Some(if lane.is_empty() {
                            "Other".into()
                        } else {
                            lane.clone()
                        })
                    } else {
                        None
                    },
                    row,
                ));
            }
        }
    } else {
        rows = (0..events.len())
            .map(|i| (Some(events[i].label.clone()), vec![i]))
            .collect();
    }
    let n = events.len();
    // Solid, so the grid doesn't show through them.
    let colors: Vec<Hsla> = mark_colors(events.iter().map(|e| e.tone), cx)
        .into_iter()
        .map(|color| look.gap.blend(color.opacity(0.94)))
        .collect();
    let grid_at: Vec<f32> = match ticks {
        Some(ts) => (0..=ts.len())
            .filter(|i| i % every == 0 || *i == ts.len())
            .map(|i| i as f32 / ts.len() as f32)
            .collect(),
        None => marks.iter().map(|m| frac(m.2)).collect(),
    };
    let (grid, hairline) = (look.grid, look.hairline);
    let first_of_lane: Vec<bool> = rows.iter().map(|r| r.0.is_some()).collect();
    let row_h = EVENT_ROW;
    let gridlines = canvas(
        |_, _, _| {},
        move |b, _, window, _| {
            for g in &grid_at {
                vline(
                    window,
                    b.origin.x + b.size.width * *g,
                    b.origin.y,
                    b.size.height,
                    grid,
                );
            }
            if laned {
                for (r, first) in first_of_lane.iter().enumerate() {
                    if *first && r > 0 {
                        hline(
                            window,
                            b.origin.x,
                            b.origin.y + px(r as f32 * row_h),
                            b.size.width,
                            hairline,
                        );
                    }
                }
            }
        },
    )
    .absolute()
    .inset_0();
    let axis = h_flex()
        .h(px(16.))
        .child(div().w(px(label_w)).flex_none())
        .child(
            div()
                .relative()
                .flex_1()
                .children(marks.iter().map(|(at, label, _)| {
                    // Numbers keep one width, so they line up; named ticks (months, phases) are words.
                    // The first and last keep inside the chart.
                    let at = frac(*at);
                    div()
                        .absolute()
                        .top_0()
                        .w(px(AXIS_NAME))
                        .flex()
                        .map(|el| {
                            if at <= 0.001 {
                                el.left_0().justify_start()
                            } else if at >= 0.999 {
                                el.right_0().justify_end()
                            } else {
                                el.left(relative(at))
                                    .ml(px(-AXIS_NAME / 2.))
                                    .justify_center()
                            }
                        })
                        .child(
                            div()
                                .truncate()
                                .when(ticks.is_none(), |el| el.font_features(figures()))
                                .text_size(px(text::META))
                                .text_color(look.muted)
                                .child(label.clone()),
                        )
                })),
        );
    let labels = v_flex()
        .w(px(label_w))
        .flex_none()
        .children(rows.iter().enumerate().map(|(r, (label, members))| {
            let solo = !laned && members.len() == 1;
            div()
                .h(px(row_h))
                .pr_3()
                .flex()
                .items_center()
                .when(laned && label.is_some() && r > 0, |el| {
                    el.border_t_1().border_color(look.hairline)
                })
                .when_some(label.clone(), |el, label| {
                    let el_label = div()
                        .w_full()
                        .truncate()
                        .text_size(px(text::LABEL))
                        .when(laned, |el| el.font_medium().text_color(look.fg))
                        .when(solo, |el| {
                            el.text_color(look.fg.opacity(0.86 * frame.presence(members[0])))
                        });
                    el.child(frame.named(el_label, "rowname", r, &label))
                })
        }));
    let track_rows = v_flex().children(rows.iter().map(|(_, members)| {
        div()
            .relative()
            .h(px(row_h))
            .children(members.iter().flat_map(|ix| {
                let ix = *ix;
                let event = &events[ix];
                let (start, end, milestone) = spans[ix];
                let color = colors[ix];
                let grown = frame.arrive(ix, n);
                let presence = frame.presence(ix);
                let hovered = frame.hover == Some(ix);
                let when = |p: &TimePoint| match p {
                    TimePoint::Number(v) => with_unit(format_tick(*v, 1.), unit),
                    TimePoint::Tick(t) => t.clone(),
                };
                let name = frame
                    .whole(&event.label)
                    .unwrap_or_else(|| event.label.clone());
                let tip = match &event.end {
                    Some(e) => format!("{} · {} – {}", name, when(&event.start), when(e)),
                    None => format!("{} · {}", name, when(&event.start)),
                };
                let (place, need) = places[ix];
                let ink = look.fg.opacity(if hovered { 1. } else { 0.86 * presence });
                let ink = if place == Words::Inside {
                    super::charts::ink_on(color).opacity(presence.max(0.6))
                } else {
                    ink
                };
                let said = || {
                    div()
                        .min_w_0()
                        .truncate()
                        .text_size(px(text::META))
                        .when(!laned, |el| el.font_features(figures()))
                        .text_color(ink)
                        .child(words[ix].clone())
                };
                let (l, r) = (frac(start), frac(start) + (frac(end) - frac(start)) * grown);
                let point = if milestone { 7. } else { 0. };
                let mark = if milestone {
                    div()
                        .absolute()
                        .top_0()
                        .h_full()
                        .left(relative(l))
                        .ml(px(-7.)) // scale: ok, centres the mark on its point
                        .w(px(14.))
                        .flex()
                        .items_center()
                        .opacity(grown)
                        .child(
                            canvas(
                                |_, _, _| {},
                                move |b, _, window, _| {
                                    let c = b.center();
                                    let r = px(if hovered { 7. } else { 6. });
                                    let mut p = PathBuilder::fill();
                                    p.add_polygon(
                                        &[
                                            gpui_kit::point(c.x, c.y - r),
                                            gpui_kit::point(c.x + r, c.y),
                                            gpui_kit::point(c.x, c.y + r),
                                            gpui_kit::point(c.x - r, c.y),
                                        ],
                                        true,
                                    );
                                    if let Ok(p) = p.build() {
                                        window.paint_path(p, color.opacity(presence));
                                    }
                                },
                            )
                            .flex_none()
                            .size(px(14.)),
                        )
                } else {
                    div()
                        .absolute()
                        .top(px((row_h - BAR) / 2.))
                        .h(px(BAR))
                        .left(relative(l))
                        .w(relative((r - l).max(0.)))
                        .min_w(px(3.))
                        // Bars that touch keep a hairline between them.
                        .pr(px(2.))
                        .child(
                            div()
                                .size_full()
                                .rounded(px(radius::TAG))
                                .bg(look.gap.blend(color.opacity(presence)))
                                .flex()
                                .items_center()
                                .px(px(if place == Words::Inside { 7. } else { 0. }))
                                .overflow_hidden()
                                .when(place == Words::Inside, |el| {
                                    el.child(said().font_medium().opacity(grown))
                                }),
                        )
                };
                let mark = mark
                    .id(frame.id("event", ix))
                    .test_support()
                    .on_hover(frame.on_hover(ix))
                    .tip(tip)
                    .into_any_element();
                let beside = matches!(place, Words::After | Words::Before).then(|| {
                    let el = div()
                        .absolute()
                        .top_0()
                        .h_full()
                        .flex()
                        .items_center()
                        .opacity(grown);
                    if place == Words::After {
                        el.left(relative(frac(end))).right_0().pl(px(point + 5.))
                    } else {
                        el.right(relative(1. - l))
                            .max_w(px(need + point))
                            .pr(px(point + 5.))
                    }
                    .child(said())
                    .into_any_element()
                });
                std::iter::once(mark).chain(beside)
            }))
    }));
    v_flex()
        .id(frame.id("timeline", 0))
        .test_support()
        .w_full()
        .gap(px(8.))
        .child(axis)
        .child(
            h_flex().w_full().items_start().child(labels).child(
                div()
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .child(gridlines)
                    .child(track_rows),
            ),
        )
        .into_any_element()
}

// ---------- flow ----------

/// The least width of a place in a rank.
const MIN_SLOT: f32 = 88.;
/// Between a line that goes back up and the boxes it passes, and between two such lines.
const PASS: f32 = 16.;

/// Round a group's boxes, and over them, where its name stands.
const GROUP_PAD: f32 = 12.;
const GROUP_TOP: f32 = 25.;

/// The way an edge that points back up takes, clear of every box.
#[derive(Clone, Copy, PartialEq)]
enum Way {
    /// Out of the side both boxes have free, and up beside the diagram.
    Right,
    Left,
    /// Something stands beside one of them: out below it, up the right side, in from above.
    Around,
    /// Back to the same box.
    Loop,
}

/// A path along `pts`, its corners rounded.
pub(super) fn elbow(path: &mut PathBuilder, pts: &[Point<Pixels>], r: f32) {
    path.move_to(pts[0]);
    for i in 1..pts.len() - 1 {
        let (a, b, c) = (pts[i - 1], pts[i], pts[i + 1]);
        let toward = |p: Point<Pixels>| {
            let (dx, dy) = (f32::from(p.x - b.x), f32::from(p.y - b.y));
            let len = dx.hypot(dy).max(0.001);
            let k = r.min(len / 2.) / len;
            point(b.x + px(dx * k), b.y + px(dy * k))
        };
        path.line_to(toward(a));
        path.curve_to(toward(c), b);
    }
    path.line_to(pts[pts.len() - 1]);
}

pub(super) fn flow(nodes: &[FlowNode], edges: &[FlowEdge], frame: &Frame, cx: &App) -> AnyElement {
    let look = frame.look.clone();
    let narrow = frame.narrow();
    let index = |id: &str| nodes.iter().position(|n| n.id == id).unwrap_or(0);
    let pairs: Vec<(usize, usize)> = edges
        .iter()
        .map(|e| (index(&e.from), index(&e.to)))
        .collect();
    let group_names: Vec<String> =
        nodes
            .iter()
            .filter_map(|n| n.group.clone())
            .fold(Vec::new(), |mut acc, g| {
                if !acc.contains(&g) {
                    acc.push(g);
                }
                acc
            });
    let groups: Vec<Option<usize>> = nodes
        .iter()
        .map(|n| {
            n.group
                .as_ref()
                .and_then(|g| group_names.iter().position(|x| x == g))
        })
        .collect();
    let layout = flow_layout(nodes.len(), &pairs, &groups);
    let grouped = !group_names.is_empty();
    let details = !narrow && nodes.iter().any(|n| n.detail.is_some());
    let slots = layout.slots as f32;
    // Which way each edge that points back up goes, and the room beside the diagram for them.
    let ways: Vec<Option<Way>> = pairs
        .iter()
        .enumerate()
        .map(|(e, (from, to))| {
            if from == to {
                return Some(Way::Loop);
            }
            if !layout.back[e] && layout.rank[*to] > layout.rank[*from] {
                return None;
            }
            let clear = |right: bool| {
                [*from, *to].into_iter().all(|v| {
                    (0..nodes.len()).all(|o| {
                        o == v
                            || layout.rank[o] != layout.rank[v]
                            || (layout.x[o] < layout.x[v]) == right
                    })
                })
            };
            Some(if clear(true) {
                Way::Right
            } else if clear(false) {
                Way::Left
            } else {
                Way::Around
            })
        })
        .collect();
    let beside = |left: bool| -> f32 {
        let its: Vec<usize> = (0..ways.len())
            .filter(|e| ways[*e].is_some_and(|w| (w == Way::Left) == left))
            .collect();
        if its.is_empty() {
            return 0.;
        }
        // In a narrow column the words stand on the line instead of beside it.
        let words = its
            .iter()
            .filter_map(|e| edges[*e].label.as_deref().filter(|_| !narrow))
            .map(|l| text_width(l) + 10.)
            .fold(0., f32::max)
            .min(130.);
        its.len() as f32 * PASS + 4. + words
    };
    let (left_w, right_w) = (beside(true), beside(false));
    let slot_px = ((frame.width - left_w - right_w) / slots).max(MIN_SLOT);
    // Every box the same width: as wide as the longest name needs, no wider than its place.
    let pad = 6.;
    let size = if narrow { text::META } else { text::LABEL };
    let need = nodes
        .iter()
        .map(|n| {
            let detail = n.detail.as_deref().filter(|_| details);
            (text_width(&n.label) * size / text::LABEL).max(detail.map_or(0., text_width) * 0.93)
        })
        .fold(0., f32::max)
        + 28.;
    let max_node = need.clamp(112., 240.);
    let inner = if narrow { 7. } else { 12. };
    let room = max_node.min(slot_px - pad * 2.) - inner * 2.;
    // A name too long for that takes two lines rather than losing its end.
    let two = nodes
        .iter()
        .any(|n| text_width(&n.label) * size / text::LABEL > room);
    let node_h = 32. + if details { 16. } else { 0. } + if two { 15. } else { 0. };
    let labelled = edges.iter().any(|e| e.label.is_some());
    // An edge's words stand on it, half way down its first stretch and clear of a group's edge.
    // Where they'd run into another's, each rank gets room for more than one line of them.
    let said: Vec<usize> = (0..edges.len())
        .filter(|e| edges[*e].label.is_some() && ways[*e].is_none())
        .collect();
    let words: Vec<LineWords> = said
        .iter()
        .map(|e| {
            let (from, to) = pairs[*e];
            let next = layout.routes[*e].first().map_or(layout.x[to], |(_, x)| *x);
            let label = edges[*e].label.as_deref().unwrap_or_default();
            LineWords {
                rank: layout.rank[from],
                from: (layout.x[from] + 0.5) * slot_px,
                to: (next + 0.5) * slot_px,
                wide: (text_width(label) * text::META / text::LABEL + 14.).min(150.),
            }
        })
        .collect();
    let fits = |placed: &[(f32, f32, f32)]| {
        (placed.iter().zip(&words)).all(|((_, _, wide), words)| *wide >= words.wide)
    };
    let alone = on_lines(&words, &[0.5]);
    let crowded = !fits(&alone);
    let gap = match (grouped, labelled) {
        (true, true) if crowded => 98.,
        (true, true) => 76.,
        (true, false) => 58.,
        (false, true) if crowded => 66.,
        (false, true) => 42.,
        (false, false) => 34.,
    };
    let placed = if crowded {
        let rows = if grouped {
            [42., 22., 62.]
        } else {
            [33., 13.5, 52.5]
        };
        on_lines(&words, &rows.map(|y| y / gap))
    } else {
        alone
    };
    let top = if grouped {
        GROUP_TOP + 1.
    } else if ways.contains(&Some(Way::Around)) {
        18.
    } else {
        4.
    };
    let rank_top = move |r: usize| top + r as f32 * (node_h + gap);
    let height = rank_top(layout.ranks - 1)
        + node_h
        + if grouped { GROUP_PAD + 1. } else { 4. }
        + if ways.contains(&Some(Way::Around)) {
            14.
        } else {
            0.
        };
    // A group gets a container when one fits around its nodes and nobody else's; groups that
    // interleave with others are named on their nodes instead.
    let boxed: Vec<bool> = (0..group_names.len())
        .map(|g| {
            let members: Vec<usize> = (0..nodes.len()).filter(|v| groups[*v] == Some(g)).collect();
            let (lo, hi) = members.iter().fold((f32::MAX, f32::MIN), |(lo, hi), v| {
                (lo.min(layout.x[*v]), hi.max(layout.x[*v]))
            });
            let (r0, r1) = members.iter().fold((usize::MAX, 0), |(lo, hi), v| {
                (lo.min(layout.rank[*v]), hi.max(layout.rank[*v]))
            });
            !(0..nodes.len()).any(|v| {
                groups[v] != Some(g)
                    && (r0..=r1).contains(&layout.rank[v])
                    && layout.x[v] > lo - 0.99
                    && layout.x[v] < hi + 0.99
            })
        })
        .collect();
    let colors: Vec<Hsla> = nodes
        .iter()
        .map(|n| {
            if n.tone.is_some() {
                tone(n.tone, cx)
            } else {
                look.muted
            }
        })
        .collect();
    let hover = frame.hover;
    let linked = |e: usize| hover.is_some_and(|h| pairs[e].0 == h || pairs[e].1 == h);
    let near = |v: usize| {
        hover.is_none_or(|h| {
            h == v
                || pairs
                    .iter()
                    .any(|(a, b)| (*a == h && *b == v) || (*b == h && *a == v))
        })
    };
    let enter = frame.arrive(0, 1);
    let ranks = layout.ranks;
    let node_alpha: Vec<f32> = (0..nodes.len())
        .map(|v| frame.arrive(layout.rank[v], ranks))
        .collect();
    let paint = {
        let (layout, pairs, groups, colors) = (
            layout.clone(),
            pairs.clone(),
            groups.clone(),
            colors.clone(),
        );
        // Solid, so lines that meet and the heads on them don't add up.
        let on = |k: f32| look.gap.blend(look.fg.opacity(k));
        let (edge_color, faint) = (on(if look.dark { 0.44 } else { 0.48 }), on(0.18));
        let (group_fill, group_edge) = (
            look.fg.opacity(if look.dark { 0.022 } else { 0.03 }),
            look.hairline,
        );
        let lit: Vec<bool> = (0..pairs.len()).map(linked).collect();
        let lit_color = match hover {
            Some(h) if nodes[h].tone.is_some() => colors[h],
            _ => on(0.8),
        };
        let dimmed = hover.is_some();
        let group_count = group_names.len();
        let boxed = boxed.clone();
        let ways = ways.clone();
        move |b: Bounds<Pixels>, _: (), window: &mut Window, _: &mut App| {
            let slot_w = b.size.width / slots;
            let node_w = (slot_w - px(pad * 2.)).min(px(max_node));
            let cx_of = |v: usize| b.origin.x + slot_w * (layout.x[v] + 0.5);
            let top_of = |v: usize| b.origin.y + px(rank_top(layout.rank[v]));
            for g in (0..group_count).filter(|g| boxed[*g]) {
                let members: Vec<usize> = (0..groups.len())
                    .filter(|v| groups[*v] == Some(g))
                    .collect();
                if members.is_empty() {
                    continue;
                }
                let (lo, hi) = members.iter().fold((f32::MAX, f32::MIN), |(lo, hi), v| {
                    (lo.min(layout.x[*v]), hi.max(layout.x[*v]))
                });
                let (r0, r1) = members.iter().fold((usize::MAX, 0), |(lo, hi), v| {
                    (lo.min(layout.rank[*v]), hi.max(layout.rank[*v]))
                });
                // As far round its boxes on every side, but for the name's room over them.
                let side = node_w / 2. + px(GROUP_PAD).min((slot_w - node_w) / 2. - px(2.));
                let left = b.origin.x + slot_w * (lo + 0.5) - side;
                let right = b.origin.x + slot_w * (hi + 0.5) + side;
                let tall = rank_top(r1) - rank_top(r0) + node_h + GROUP_TOP + GROUP_PAD;
                let rect = Bounds::new(
                    point(left, b.origin.y + px(rank_top(r0) - GROUP_TOP)),
                    gpui_kit::size(right - left, px(tall)),
                );
                window.paint_quad(
                    fill(rect, group_fill)
                        .corner_radii(px(fluent::surface(radius::CARD)))
                        .border_widths(px(1.))
                        .border_color(group_edge),
                );
            }
            for (e, (from, to)) in pairs.iter().enumerate() {
                // The hovered node's edges light up in its tone (or ink, untoned).
                let color = if lit[e] {
                    lit_color
                } else if dimmed {
                    faint
                } else {
                    edge_color
                };
                let color = color.opacity(enter);
                let width = if lit[e] { px(1.75) } else { px(1.25) };
                let mut path = PathBuilder::stroke(width);
                let (tip, dir);
                if let Some(way) = ways[e] {
                    let nth = ways[..e]
                        .iter()
                        .flatten()
                        .filter(|w| (**w == Way::Left) == (way == Way::Left))
                        .count() as f32;
                    let (half, middle) = (node_w / 2., px(node_h / 2.));
                    let right = b.origin.x + b.size.width + px(nth * PASS + PASS * 0.5);
                    let left = b.origin.x - px(nth * PASS + PASS * 0.5);
                    let (f, t) = (*from, *to);
                    match way {
                        Way::Right | Way::Left => {
                            let (side, x) = if way == Way::Right {
                                (1., right)
                            } else {
                                (-1., left)
                            };
                            let s = point(cx_of(f) + half * side, top_of(f) + middle);
                            tip = point(cx_of(t) + (half + px(2.)) * side, top_of(t) + middle);
                            elbow(&mut path, &[s, point(x, s.y), point(x, tip.y), tip], 8.);
                            dir = (-side, 0.);
                        }
                        Way::Loop => {
                            let x = cx_of(f) + half;
                            let s = point(x, top_of(f) + middle + px(7.));
                            tip = point(x + px(2.), top_of(f) + middle - px(7.));
                            let out = x + px(PASS * 0.9);
                            elbow(&mut path, &[s, point(out, s.y), point(out, tip.y), tip], 5.);
                            dir = (-1., 0.);
                        }
                        Way::Around => {
                            let s = point(cx_of(f) + half * 0.5, top_of(f) + px(node_h));
                            tip = point(cx_of(t) + half * 0.5, top_of(t) - px(2.));
                            let (below, above) = (s.y + px(9.), tip.y - px(12.));
                            elbow(
                                &mut path,
                                &[
                                    s,
                                    point(s.x, below),
                                    point(right, below),
                                    point(right, above),
                                    point(tip.x, above),
                                    tip,
                                ],
                                7.,
                            );
                            dir = (0., 1.);
                        }
                    }
                } else {
                    // Down through each rank it crosses, in its own slot there.
                    let slot_x = |x: f32| b.origin.x + slot_w * (x + 0.5);
                    let mut way = vec![point(cx_of(*from), top_of(*from) + px(node_h))];
                    for (r, x) in &layout.routes[e] {
                        way.push(point(slot_x(*x), b.origin.y + px(rank_top(*r))));
                        way.push(point(slot_x(*x), b.origin.y + px(rank_top(*r) + node_h)));
                    }
                    let t = point(cx_of(*to), top_of(*to) - px(2.));
                    way.push(t);
                    path.move_to(way[0]);
                    for i in 0..way.len() - 1 {
                        let (s, t) = (way[i], way[i + 1]);
                        if i % 2 == 1 {
                            path.line_to(t);
                        } else {
                            let dy = (t.y - s.y) * 0.5;
                            path.cubic_bezier_to(t, point(s.x, s.y + dy), point(t.x, t.y - dy));
                        }
                    }
                    tip = t;
                    dir = (0., 1.);
                }
                if let Ok(p) = path.build() {
                    window.paint_path(p, color);
                }
                // The arrowhead, pointing along the curve's end.
                let (dx, dy) = dir;
                let (l, w) = (6.5, 3.6);
                let base = point(tip.x - px(dx * l), tip.y - px(dy * l));
                let mut head = PathBuilder::fill();
                head.add_polygon(
                    &[
                        tip,
                        point(base.x + px(-dy * w), base.y + px(dx * w)),
                        point(base.x - px(-dy * w), base.y - px(dx * w)),
                    ],
                    true,
                );
                if let Ok(p) = head.build() {
                    window.paint_path(p, color);
                }
            }
        }
    };
    let node_els = nodes.iter().enumerate().map(|(v, node)| {
        let hovered = hover == Some(v);
        let presence = if near(v) { 1. } else { 0.4 };
        let color = colors[v];
        let toned = node.tone.is_some();
        let tag = (!narrow).then_some(()).and(
            groups[v]
                .filter(|g| !boxed[*g])
                .map(|g| group_names[g].clone()),
        );
        div()
            .absolute()
            .left(relative(layout.x[v] / slots))
            .w(relative(1. / slots))
            .top(px(rank_top(layout.rank[v])))
            .h(px(node_h))
            .px(px(pad))
            .flex()
            .justify_center()
            .opacity(node_alpha[v] * presence)
            .child(
                h_flex()
                    .id(frame.id("node", v))
                    .test_support()
                    .relative()
                    .w_full()
                    .max_w(px(max_node))
                    .h_full()
                    .px(px(inner - 1.))
                    .rounded(px(radius::BUTTON))
                    .border_1()
                    .border_color(if hovered {
                        color.opacity(0.9)
                    } else if toned {
                        color.opacity(0.55)
                    } else {
                        look.fg.opacity(if look.dark { 0.13 } else { 0.12 })
                    })
                    .bg(if toned {
                        look.popover.blend(color.opacity(0.1))
                    } else {
                        look.popover
                    })
                    .shadow(fluent::card_shadow(vec![BoxShadow {
                        color: gpui_kit::black().opacity(if look.dark { 0.35 } else { 0.06 }),
                        offset: point(px(0.), px(1.)),
                        blur_radius: px(3.),
                        spread_radius: px(0.),
                        inset: false,
                    }]))
                    .overflow_hidden()
                    .on_hover(frame.on_hover(v))
                    .child(
                        v_flex()
                            .min_w_0()
                            .w_full()
                            .gap(px(2.))
                            .child(
                                h_flex()
                                    .w_full()
                                    .gap(px(6.))
                                    .child(
                                        frame.named(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .line_clamp(if two { 2 } else { 1 })
                                                .text_size(px(size))
                                                .line_height(px(15.))
                                                .font_medium()
                                                .text_color(look.fg),
                                            "nodename",
                                            v,
                                            &node.label,
                                        ),
                                    )
                                    .when_some(tag.clone(), |el, tag| {
                                        el.child(
                                            div()
                                                .max_w(relative(0.4))
                                                .truncate()
                                                .text_size(px(text::META))
                                                .text_color(look.muted)
                                                .child(tag),
                                        )
                                    }),
                            )
                            .when_some(node.detail.as_deref().filter(|_| details), |el, detail| {
                                el.child(
                                    frame.named(
                                        div()
                                            .w_full()
                                            .truncate()
                                            .text_size(px(text::META))
                                            .text_color(look.muted),
                                        "nodedetail",
                                        v,
                                        detail,
                                    ),
                                )
                            }),
                    ),
            )
    });
    let group_labels = group_names
        .iter()
        .enumerate()
        .filter(|(g, _)| boxed[*g])
        .filter_map(|(g, name)| {
            let members: Vec<usize> = (0..nodes.len()).filter(|v| groups[*v] == Some(g)).collect();
            let lo = members
                .iter()
                .map(|v| layout.x[*v])
                .fold(f32::MAX, f32::min);
            let hi = members
                .iter()
                .map(|v| layout.x[*v])
                .fold(f32::MIN, f32::max);
            let r0 = members.iter().map(|v| layout.rank[*v]).min()?;
            let node_w = (slot_px - pad * 2.).min(max_node);
            Some(
                div()
                    .max_w(px((hi - lo) * slot_px + node_w))
                    .truncate()
                    .absolute()
                    .left(relative((lo + 0.5) / slots))
                    .ml(px(-node_w / 2.))
                    .top(px(rank_top(r0) - GROUP_TOP + 5.))
                    .text_size(px(text::META))
                    .font_medium()
                    .text_color(look.muted)
                    .child(name.clone()),
            )
        });
    let edge_labels = said.iter().zip(&placed).map(|(e, (x, down, wide))| {
        let e = *e;
        let label = edges[e].label.clone().unwrap_or_default();
        let y = rank_top(layout.rank[pairs[e].0]) + node_h + gap * down - 8.5;
        div()
            .absolute()
            .left(relative(x / (slots * slot_px)))
            .ml(px(-*wide / 2.))
            .w(px(*wide))
            .top(px(y))
            .flex()
            .justify_center()
            .opacity(enter)
            .child(
                div()
                    .px(px(6.))
                    .h(px(17.))
                    .flex()
                    .items_center()
                    .rounded(px(radius::TAG))
                    // Opaque: the line stops for the words.
                    .bg(look.gap)
                    .text_size(px(text::META))
                    .text_color(if linked(e) { look.fg } else { look.muted })
                    .max_w_full()
                    .child(div().min_w_0().truncate().child(label)),
            )
    });
    // Those that go back up have theirs beside the line, outside the diagram.
    let back_labels: Vec<AnyElement> = [true, false]
        .into_iter()
        .flat_map(|left| {
            let its: Vec<usize> = (0..edges.len())
                .filter(|e| edges[*e].label.is_some())
                .filter(|e| ways[*e].is_some_and(|w| (w == Way::Left) == left))
                .collect();
            let lines = ways
                .iter()
                .flatten()
                .filter(|w| (**w == Way::Left) == left)
                .count();
            let clear = lines as f32 * PASS + 2.;
            let want: Vec<f32> = its
                .iter()
                .map(|e| {
                    let (from, to) = pairs[*e];
                    if narrow {
                        // Between two ranks, where no box is in the way.
                        let above = layout.rank[from].min(layout.rank[to]);
                        return rank_top(above) + node_h + gap / 2.;
                    }
                    (rank_top(layout.rank[from]) + rank_top(layout.rank[to]) + node_h) / 2.
                })
                .collect();
            let at = spread(&want, 18., 9., height - 9.);
            let width = if left { left_w } else { right_w };
            its.into_iter()
                .zip(at)
                .map(|(e, y)| {
                    div()
                        .absolute()
                        .top(px(y - 9.))
                        .h(px(18.))
                        .when(!narrow, |el| el.w(px((width - clear).max(20.))))
                        .when(narrow, |el| {
                            // Opaque: the line stops for the words.
                            el.max_w(px(72.)).bg(look.gap).px(px(2.))
                        })
                        .flex()
                        .items_center()
                        .when(left, |el| {
                            el.left(px(-width)).when(!narrow, |el| el.justify_end())
                        })
                        .when(!left, |el| el.right(px(-width)))
                        .text_size(px(text::META))
                        .text_color(if linked(e) { look.fg } else { look.muted })
                        .opacity(enter)
                        .child(
                            div()
                                .min_w_0()
                                .truncate()
                                .child(edges[e].label.clone().unwrap_or_default()),
                        )
                        .into_any_element()
                })
                .collect::<Vec<_>>()
        })
        .collect();
    div()
        .id(frame.id("flow", 0))
        .test_support()
        .w_full()
        .pl(px(left_w))
        .pr(px(right_w))
        // Boxes side by side keep a width their names can be read at: past it, it scrolls.
        .when(slots * MIN_SLOT > frame.width - left_w - right_w, |el| {
            el.overflow_x_scroll()
        })
        .child(
            div()
                .relative()
                .w_full()
                .min_w(px(slots * MIN_SLOT))
                .h(px(height))
                .child(canvas(|_, _, _| {}, paint).absolute().inset_0())
                .children(group_labels)
                .children(node_els)
                .children(edge_labels)
                .children(back_labels),
        )
        .into_any_element()
}

// ---------- layers ----------

pub(super) fn layers(layers: &[Layer], frame: &Frame, cx: &App) -> AnyElement {
    let look = frame.look.clone();
    let narrow = frame.narrow();
    let n = layers.len();
    let rows: Rc<RefCell<Vec<Option<Bounds<Pixels>>>>> = Rc::new(RefCell::new(vec![None; n]));
    let colors = series_colors(layers.iter().map(|l| l.tone), cx);
    let hover = frame.hover;
    let lift = frame.lift;
    // The stack builds itself bottom layer first, the way a cairn does.
    let settle: Vec<f32> = (0..n).map(|i| frame.arrive(n - 1 - i, n)).collect();
    let paint = {
        let (rows, colors, base, edge, settle) = (
            rows.clone(),
            colors.clone(),
            look.gap,
            look.fg,
            settle.clone(),
        );
        let items: Vec<usize> = layers.iter().map(|l| l.items.len()).collect();
        let dark = look.dark;
        let leader = look.fg.opacity(0.18);
        move |b: Bounds<Pixels>, _: (), window: &mut Window, _: &mut App| {
            let rows = rows.borrow();
            let pw = f32::from(b.size.width) * 0.8;
            let ph = pw * 0.44;
            let cx = f32::from(b.origin.x) + f32::from(b.size.width) * 0.45;
            let thick = 6.;
            // Back to front: the bottom layer first, so the ones above sit over it.
            for i in (0..rows.len()).rev() {
                let Some(row) = rows[i] else { continue };
                let picked = hover == Some(i);
                let k = settle[i];
                let cy = f32::from(row.center().y)
                    - (1. - k) * 28.
                    - if picked { 9. * lift } else { 0. };
                let alpha = k * match hover {
                    Some(h) if h != i => 1. - 0.6 * lift,
                    _ => 1.,
                };
                if alpha <= 0. {
                    continue;
                }
                let c = colors[i];
                let at = |x: f32, y: f32| point(px(x), px(y));
                let (l, t, r, bot) = (
                    at(cx - pw / 2., cy),
                    at(cx, cy - ph / 2.),
                    at(cx + pw / 2., cy),
                    at(cx, cy + ph / 2.),
                );
                let down = |p: Point<Pixels>| point(p.x, p.y + px(thick));
                // The slab's two visible sides, then its face.
                let side = base.blend(c.opacity(if dark { 0.42 } else { 0.5 }));
                let side2 = base.blend(c.opacity(if dark { 0.3 } else { 0.38 }));
                let face = base.blend(c.opacity(if picked {
                    0.34
                } else if dark {
                    0.2
                } else {
                    0.16
                }));
                let poly = |window: &mut Window, pts: &[Point<Pixels>], color: Hsla| {
                    let mut p = PathBuilder::fill();
                    p.add_polygon(pts, true);
                    if let Ok(p) = p.build() {
                        window.paint_path(p, color.opacity(alpha));
                    }
                };
                poly(window, &[l, bot, down(bot), down(l)], side);
                poly(window, &[bot, r, down(r), down(bot)], side2);
                poly(window, &[l, t, r, bot], face);
                // Its rim: the back edges catch the light, the front ones the tone.
                let mut rim = PathBuilder::stroke(px(1.));
                rim.add_polygon(&[l, t, r], false);
                if let Ok(p) = rim.build() {
                    window.paint_path(p, edge.opacity(if dark { 0.22 } else { 0.18 } * alpha));
                }
                let mut front = PathBuilder::stroke(px(if picked { 1.5 } else { 1. }));
                front.add_polygon(&[l, bot, r], false);
                if let Ok(p) = front.build() {
                    window.paint_path(p, c.opacity((if picked { 1. } else { 0.75 }) * alpha));
                }
                // What it holds, as blocks on its face.
                let count = items[i].min(8);
                if count > 0 {
                    let cols = (count as f32).sqrt().ceil() as usize;
                    let lines = count.div_ceil(cols);
                    let on = |u: f32, v: f32| {
                        at(
                            f32::from(l.x)
                                + (f32::from(t.x) - f32::from(l.x)) * u
                                + (f32::from(bot.x) - f32::from(l.x)) * v,
                            f32::from(l.y)
                                + (f32::from(t.y) - f32::from(l.y)) * u
                                + (f32::from(bot.y) - f32::from(l.y)) * v,
                        )
                    };
                    for j in 0..count {
                        let (col, line) = ((j % cols) as f32, (j / cols) as f32);
                        let (du, dv) = (0.64 / cols as f32, 0.64 / lines as f32);
                        let (u0, v0) = (0.18 + col * du, 0.18 + line * dv);
                        let (u1, v1) = (u0 + du * 0.7, v0 + dv * 0.7);
                        let quad = [on(u0, v0), on(u1, v0), on(u1, v1), on(u0, v1)];
                        let raised: Vec<Point<Pixels>> =
                            quad.iter().map(|p| point(p.x, p.y - px(2.5))).collect();
                        poly(
                            window,
                            &[quad[3], quad[2], quad[1], raised[1], raised[2], raised[3]],
                            base.blend(c.opacity(0.55)),
                        );
                        poly(
                            window,
                            &raised,
                            base.blend(c.opacity(if dark { 0.75 } else { 0.62 })),
                        );
                    }
                }
                // A leader from its right corner across to its row.
                let lx = f32::from(r.x);
                let right = f32::from(b.origin.x + b.size.width);
                if right > lx + 6. {
                    hline(
                        window,
                        px(lx + 4.),
                        px(cy),
                        px(right - lx - 4.),
                        if picked {
                            c.opacity(0.7)
                        } else {
                            leader.opacity(alpha)
                        },
                    );
                    dot(window, point(px(lx + 2.), px(cy)), px(2.), c.opacity(alpha));
                }
            }
        }
    };
    let row_els = layers.iter().enumerate().map(|(ix, layer)| {
        let rows = rows.clone();
        let hovered = hover == Some(ix);
        v_flex()
            .id(frame.id("layer", ix))
            .test_support()
            .relative()
            .gap(px(4.))
            .px(px(12.))
            .py(px(8.))
            .rounded(px(radius::BUTTON))
            .border_1()
            .border_color(if hovered {
                colors[ix].opacity(0.45)
            } else {
                gpui_kit::transparent_black()
            })
            .when(hovered, |el| el.bg(look.fg.opacity(0.035)))
            .opacity(frame.presence(ix).max(0.45) * (0.3 + 0.7 * settle[ix]))
            .on_hover(frame.on_hover(ix))
            .child(
                canvas(
                    move |b, _, _| rows.borrow_mut()[ix] = Some(b),
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0(),
            )
            .child(
                h_flex()
                    .gap(px(8.))
                    .child(
                        div()
                            .flex_none()
                            .font_features(figures())
                            .text_size(px(text::META))
                            .text_color(look.muted)
                            .child(format!("{:02}", ix + 1)),
                    )
                    .child(
                        frame.named(
                            div()
                                .min_w_0()
                                .truncate()
                                .text_size(px(text::BODY))
                                .font_semibold()
                                .text_color(look.fg),
                            "layername",
                            ix,
                            &layer.label,
                        ),
                    ),
            )
            .when_some(layer.detail.clone(), |el, detail| {
                el.child(
                    div()
                        .text_size(px(text::LABEL))
                        .line_height(relative(1.4))
                        .text_color(look.muted)
                        .child(detail),
                )
            })
            .when(!layer.items.is_empty(), |el| {
                el.child(
                    h_flex()
                        .flex_wrap()
                        .gap(px(4.))
                        .children(layer.items.iter().map(|item| {
                            div()
                                .px(px(6.))
                                .h(px(19.))
                                .flex()
                                .items_center()
                                .rounded(px(fluent::control(radius::CONTROL)))
                                .border_1()
                                .border_color(look.hairline)
                                .bg(look.fg.opacity(0.03))
                                .text_size(px(text::META))
                                .text_color(look.fg.opacity(0.82))
                                .max_w_full()
                                .child(div().min_w_0().truncate().child(item.clone()))
                        })),
                )
            })
    });
    div()
        .id(frame.id("layers", 0))
        .test_support()
        .w_full()
        .child(
            h_flex()
                .w_full()
                .items_stretch()
                .child(
                    div()
                        .relative()
                        .flex_none()
                        .w(relative(if narrow { 0.36 } else { 0.4 }))
                        .max_w(px(300.))
                        .child(canvas(|_, _, _| {}, paint).absolute().inset_0()),
                )
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .gap(px(4.))
                        // A slab is taller than a short row: its corners need the room.
                        .py(px(if narrow { 10. } else { 22. }))
                        .children(row_els),
                ),
        )
        .into_any_element()
}
