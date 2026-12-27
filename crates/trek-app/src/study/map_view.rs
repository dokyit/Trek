//! A topic's concept map, drawn: each claim the learner holds as a card on a trail that runs
//! left to right by what it needs (foundations first), the links between them as curves, and a
//! dot on each saying how well it's held (`constellation::Mark`). Click a claim for what it rests
//! on, what it leads to, its recall cards, how practising it went and the sessions it came from.
//! Tick claims to practise just those; Review goes over the map's cards.
//!
//! The map stays a Markdown file the tutor writes (`map/<slug>.md`); this page only reads it.
//! "Open as text" opens the file itself.

use super::constellation::{self, Mark};
use super::tick_box;
use crate::fluent;
use crate::scale::{radius, text};
use crate::ui::Tip as _;
use crate::workspace::{Route, Workspace};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::cell::Cell;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::rc::Rc;
use trek_core::store::now_ms;
use trek_core::study::graph::{self, Map, Outcome};
use trek_core::study::review::{self, Memory};
use trek_core::study::{self, Kind};
use trek_i18n::t;

use crate::assets::Lucide as L;

/// A claim's card on the trail: at most this wide, at least the narrower width when the trail
/// is fitted into a small page; tall enough for its id and three lines.
const NODE_W: f32 = 212.;
const NODE_MIN_W: f32 = 160.;
const NODE_H: f32 = 84.;
/// Between ranks (across) and between claims in a rank (down); top to bottom, between ranks
/// (down) and claims in a rank (across).
const GAP_X: f32 = 64.;
const GAP_Y: f32 = 18.;
const GAP_DOWN: f32 = 40.;
const GAP_ACROSS: f32 = 16.;
const PAD: f32 = 24.;
/// The detail panel.
const PANEL: f32 = 340.;

pub struct MapPage {
    workspace: Entity<Workspace>,
    focus: FocusHandle,
    path: PathBuf,
    map: Option<Map>,
    memory: BTreeMap<String, Memory>,
    selected: Option<usize>,
    picked: Vec<usize>,
    loaded: bool,
    /// The trail's room at the last layout, so the next one fits it.
    room: Rc<Cell<Size<Pixels>>>,
    _read: Option<Task<()>>,
}

impl MapPage {
    pub fn new(workspace: Entity<Workspace>, path: PathBuf, cx: &mut Context<Self>) -> Self {
        let mut this = Self {
            workspace,
            focus: cx.focus_handle(),
            path,
            map: None,
            memory: BTreeMap::new(),
            selected: None,
            picked: vec![],
            loaded: false,
            room: Rc::default(),
            _read: None,
        };
        this.reload(cx);
        this
    }

    pub fn path(&self) -> &std::path::Path {
        &self.path
    }

    pub fn focus_handle(&self) -> &FocusHandle {
        &self.focus
    }

    /// Read the map and how its cards stand (off the main thread). Again when a session changes it.
    pub fn reload(&mut self, cx: &mut Context<Self>) {
        let path = self.path.clone();
        let read = cx.background_spawn(async move {
            (graph::read(&path), review::memory(&study::dir(), now_ms()))
        });
        self._read = Some(cx.spawn(async move |this, cx| {
            let (map, memory) = read.await;
            let _ = this.update(cx, |this, cx| {
                if this.map != map || this.memory != memory || !this.loaded {
                    let n = map.as_ref().map_or(0, |m| m.claims.len());
                    this.selected = this.selected.filter(|s| *s < n);
                    this.picked.retain(|p| *p < n);
                    this.map = map;
                    this.memory = memory;
                    this.loaded = true;
                    cx.notify();
                }
            });
        }));
    }

    fn slug(&self) -> String {
        self.map.as_ref().map_or_else(
            || {
                self.path
                    .file_stem()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_default()
            },
            |m| m.slug.clone(),
        )
    }

    fn mark(&self, claim: &str) -> Mark {
        Mark::of(self.memory.get(&format!("{}#{claim}", self.slug())))
    }

    fn toggle_pick(&mut self, v: usize, cx: &mut Context<Self>) {
        match self.picked.iter().position(|p| *p == v) {
            Some(i) => {
                self.picked.remove(i);
            }
            None => self.picked.push(v),
        }
        cx.notify();
    }

    /// Practise the ticked claims (or, with none ticked, the selected one), carrying on the map.
    fn practise_picked(&mut self, cx: &mut Context<Self>) {
        let Some(map) = &self.map else { return };
        let mut chosen = self.picked.clone();
        if chosen.is_empty() {
            chosen.extend(self.selected);
        }
        chosen.sort();
        let ids: Vec<&str> = chosen
            .iter()
            .filter_map(|v| map.claims.get(*v))
            .map(|c| c.id.as_str())
            .collect();
        let topic = if ids.is_empty() {
            map.title.clone()
        } else {
            format!("{} ({})", map.title, ids.join(", "))
        };
        let path = self.path.clone();
        self.workspace.update(cx, |ws, cx| {
            ws.start_study(Kind::Practice, topic, Some(path), cx)
        });
    }

    fn header(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let ws = self.workspace.clone();
        let (title, facts) = match &self.map {
            Some(m) => {
                let due = m
                    .claims
                    .iter()
                    .filter(|c| self.mark(&c.id) == Mark::Due)
                    .count();
                let mut facts = vec![
                    t!("study-count-ideas", count = m.claims.len()),
                    t!("study-count-links", count = m.links.len()),
                    t!("study-count-cards", count = m.cards.len()),
                ];
                if !m.practice.is_empty() {
                    facts.push(t!("study-count-practised", count = m.practice.len()));
                }
                if due > 0 {
                    facts.push(t!("study-count-due", count = due));
                }
                (m.title.clone(), facts.join(" · "))
            }
            None => (super::review::deck_title(&self.slug()), String::new()),
        };
        let open_text = {
            let ws = self.workspace.clone();
            let path = self.path.clone();
            move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                let path = path.clone();
                ws.update(cx, |ws, cx| ws.navigate(Route::Editor { path }, cx))
            }
        };
        let deck = self.slug();
        let learn_path = self.path.clone();
        let learn_title = self
            .map
            .as_ref()
            .map_or_else(|| title.clone(), |m| m.title.clone());
        let picked = self.picked.len();
        h_flex()
            .w_full()
            .gap(px(12.))
            .px(px(PAD))
            .pt(px(24.))
            .pb(px(12.))
            .child(
                Button::new("study-map-back")
                    .ghost()
                    .small()
                    .icon(Icon::new(L::ArrowLeft))
                    .tooltip(t!("study-back-tip"))
                    .on_click(move |_, _, cx| {
                        ws.update(cx, |ws, cx| ws.navigate(Route::Study, cx))
                    }),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .truncate()
                            .text_size(px(text::TITLE))
                            .font_semibold()
                            .child(title),
                    )
                    .child(
                        div()
                            .id("study-map-facts")
                            .test_support()
                            .truncate()
                            .text_size(px(text::LABEL))
                            .text_color(theme.muted_foreground)
                            .child(facts),
                    ),
            )
            .child(
                Button::new("study-map-page-learn")
                    .ghost()
                    .small()
                    .icon(Icon::new(L::BookOpen))
                    .label(t!("study-learn-more"))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let (t, p) = (learn_title.clone(), learn_path.clone());
                        this.workspace
                            .update(cx, |ws, cx| ws.start_study(Kind::Learn, t, Some(p), cx))
                    })),
            )
            .child(
                Button::new("study-map-page-practice")
                    .ghost()
                    .small()
                    .icon(Icon::new(L::Repeat))
                    .label(if picked > 0 {
                        t!("study-map-practise-count", count = picked)
                    } else {
                        t!("study-map-practise")
                    })
                    .tooltip(t!("study-map-practise-tip"))
                    .on_click(cx.listener(|this, _, _, cx| this.practise_picked(cx))),
            )
            .child(
                Button::new("study-map-page-review")
                    .ghost()
                    .small()
                    .icon(Icon::new(L::Layers))
                    .label(t!("study-review-start"))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        super::review::open(&this.workspace, Some(deck.clone()), cx)
                    })),
            )
            .child(
                Button::new("study-map-text")
                    .ghost()
                    .small()
                    .icon(Icon::new(L::FileText))
                    .tooltip(t!("study-map-open-file"))
                    .on_click(open_text),
            )
            .into_any_element()
    }

    /// The trail: claims placed by what they need, curves between, one card each.
    fn trail(&self, map: &Map, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let n = map.claims.len();
        let edges = map.edges();
        let (_, layout) = constellation::positions(n, &edges);
        let room = self.room.get();
        let fit = Fit::of(layout.ranks, layout.slots, room);
        let (node_w, down) = (fit.node_w, fit.down);
        let (left, top): (Box<dyn Fn(usize) -> f32>, Box<dyn Fn(usize) -> f32>) = if down {
            (
                Box::new(|v| PAD + layout.x[v] * (node_w + GAP_ACROSS)),
                Box::new(|v| PAD + layout.rank[v] as f32 * (NODE_H + GAP_DOWN)),
            )
        } else {
            (
                Box::new(|v| PAD + layout.rank[v] as f32 * (node_w + GAP_X)),
                Box::new(|v| PAD + layout.x[v] * (NODE_H + GAP_Y)),
            )
        };
        let (width, height) = (fit.width, fit.height);
        let selected = self.selected;
        let lit: Vec<bool> = edges
            .iter()
            .map(|(a, b)| selected.is_some_and(|s| s == *a || s == *b))
            .collect();
        let fg = theme.foreground;
        let boxes: Vec<(f32, f32)> = (0..n).map(|v| (left(v), top(v))).collect();
        let paint_edges = {
            let (edges, boxes, lit) = (edges.clone(), boxes.clone(), lit.clone());
            move |b: Bounds<Pixels>, _: (), window: &mut Window, _: &mut App| {
                for (e, (from, to)) in edges.iter().enumerate() {
                    let (fx, fy) = boxes[*from];
                    let (tx, ty) = boxes[*to];
                    let o = b.origin;
                    let (s, t) = if down {
                        (
                            point(o.x + px(fx + node_w / 2.), o.y + px(fy + NODE_H)),
                            point(o.x + px(tx + node_w / 2.), o.y + px(ty - 3.)),
                        )
                    } else {
                        (
                            point(o.x + px(fx + node_w), o.y + px(fy + NODE_H / 2.)),
                            point(o.x + px(tx - 3.), o.y + px(ty + NODE_H / 2.)),
                        )
                    };
                    let color = if lit[e] {
                        fg.opacity(0.7)
                    } else if selected.is_some() {
                        fg.opacity(0.1)
                    } else {
                        fg.opacity(0.22)
                    };
                    let mut path = PathBuilder::stroke(px(if lit[e] { 1.75 } else { 1.25 }));
                    path.move_to(s);
                    let dx = (t.x - s.x) * 0.5;
                    let dy = (t.y - s.y) * 0.5;
                    if down && t.y > s.y {
                        path.cubic_bezier_to(t, point(s.x, s.y + dy), point(t.x, t.y - dy));
                    } else if down {
                        let bulge = px(40.);
                        path.cubic_bezier_to(t, point(s.x, s.y + bulge), point(t.x, t.y - bulge));
                    } else if t.x > s.x {
                        path.cubic_bezier_to(t, point(s.x + dx, s.y), point(t.x - dx, t.y));
                    } else {
                        // Back across (a loop in the map): round the far side.
                        let bulge = px(40.);
                        path.cubic_bezier_to(t, point(s.x + bulge, s.y), point(t.x - bulge, t.y));
                    }
                    if let Ok(p) = path.build() {
                        window.paint_path(p, color);
                    }
                    let (l, w) = (6., 3.4);
                    let mut head = PathBuilder::fill();
                    let (a, c) = if down {
                        (
                            point(t.x - px(w), t.y - px(l)),
                            point(t.x + px(w), t.y - px(l)),
                        )
                    } else {
                        (
                            point(t.x - px(l), t.y - px(w)),
                            point(t.x - px(l), t.y + px(w)),
                        )
                    };
                    head.add_polygon(&[t, a, c], true);
                    if let Ok(p) = head.build() {
                        window.paint_path(p, color);
                    }
                }
            }
        };
        let nodes = map.claims.iter().enumerate().map(|(v, c)| {
            let mark = self.mark(&c.id);
            let (fill, ring) = constellation::dot_colors(mark, cx);
            let on = selected == Some(v);
            let near = selected.is_none_or(|s| {
                s == v
                    || edges
                        .iter()
                        .any(|(a, b)| (*a == s && *b == v) || (*b == s && *a == v))
            });
            let picked = self.picked.contains(&v);
            div()
                .id(("study-claim", v))
                .test_support()
                .absolute()
                .left(px(boxes[v].0))
                .top(px(boxes[v].1))
                .w(px(node_w))
                .h(px(NODE_H))
                .px(px(12.))
                .py(px(8.))
                .flex()
                .gap(px(8.))
                .rounded(px(fluent::control(radius::BUTTON)))
                .border_1()
                .border_color(if on {
                    fg.opacity(0.55)
                } else {
                    fg.opacity(0.1)
                })
                .bg(theme.background)
                .opacity(if near { 1. } else { 0.45 })
                .cursor_pointer()
                .hover(|s| s.border_color(fg.opacity(0.3)))
                .tip(format!("{} · {}", c.id, mark.label()))
                .child(
                    div()
                        .flex_none()
                        .mt(px(4.))
                        .size(px(9.))
                        .rounded_full()
                        .bg(fill)
                        .border_1()
                        .border_color(ring),
                )
                // The claim, up to four lines (its id and the rest are in the tip and the panel).
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(px(text::LABEL))
                        .line_height(px(15.))
                        .line_clamp(4)
                        .text_ellipsis()
                        .child(c.text.clone()),
                )
                .child(
                    div()
                        .id(("study-pick-claim", v))
                        .test_support()
                        .flex_none()
                        .tip(t!("study-map-pick-idea"))
                        .child(tick_box(
                            SharedString::from(format!("study-pick-claim-{v}")),
                            picked,
                            cx,
                        ))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.toggle_pick(v, cx)
                        })),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.selected = if this.selected == Some(v) {
                        None
                    } else {
                        Some(v)
                    };
                    cx.notify();
                }))
        });
        // Measure the room each layout; when it changes, draw again to fit it.
        let measure = {
            let room = self.room.clone();
            let me = cx.entity().downgrade();
            canvas(
                move |b, _, cx| {
                    let was = room.get();
                    if (was.width - b.size.width).abs() > px(1.)
                        || (was.height - b.size.height).abs() > px(1.)
                    {
                        room.set(b.size);
                        let me = me.clone();
                        cx.defer(move |cx| {
                            let _ = me.update(cx, |_, cx| cx.notify());
                        });
                    }
                },
                |_, _, _, _| {},
            )
            .absolute()
            .inset_0()
        };
        div()
            .relative()
            .size_full()
            .child(measure)
            .child(
                div()
                    .id("study-map-trail")
                    .test_support()
                    .size_full()
                    .overflow_scroll()
                    .child(
                        div()
                            .relative()
                            // Narrower than its room: centred in it.
                            .ml(px((f32::from(room.width) - width).max(0.) / 2.))
                            .w(px(width))
                            .h(px(height))
                            .child(canvas(|_, _, _| {}, paint_edges).absolute().inset_0())
                            .children(nodes),
                    ),
            )
            .into_any_element()
    }

    /// The selected claim, in full: what it is, what it rests on and leads to, its cards, how
    /// practising it went, and the sessions it came from.
    fn detail(&self, map: &Map, v: usize, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let muted = theme.muted_foreground;
        let c = &map.claims[v];
        let mark = self.mark(&c.id);
        let memory = match self.memory.get(&format!("{}#{}", self.slug(), c.id)) {
            Some(Memory::Solid(r)) => {
                t!("study-memory-solid", percent = format!("{:.0}", r * 100.))
            }
            Some(Memory::Due) => t!("study-memory-due"),
            Some(Memory::Learning) => t!("study-memory-learning"),
            Some(Memory::New) => t!("study-memory-new"),
            None => t!("study-memory-none"),
        };
        let label = |words: String| {
            div()
                .pt(px(8.))
                .text_size(px(text::LABEL))
                .font_medium()
                .text_color(muted)
                .child(words)
        };
        let id_of = |s: &str| map.claims.iter().position(|c| c.id == s);
        let rests: Vec<AnyElement> = map
            .links
            .iter()
            .filter(|l| l.to == c.id)
            .map(|l| {
                div()
                    .text_size(px(text::LABEL))
                    .child(format!("{} → {}: {}", l.from.join(", "), l.to, l.why))
                    .into_any_element()
            })
            .chain(
                c.needs
                    .iter()
                    .filter(|n| !map.links.iter().any(|l| l.to == c.id && l.from.contains(n)))
                    .map(|n| {
                        let text = id_of(n)
                            .map(|i| format!("{n}: {}", map.claims[i].text))
                            .unwrap_or_else(|| n.clone());
                        div()
                            .text_size(px(text::LABEL))
                            .child(text)
                            .into_any_element()
                    }),
            )
            .collect();
        let leads: Vec<AnyElement> = map
            .links
            .iter()
            .filter(|l| l.from.contains(&c.id))
            .map(|l| {
                div()
                    .text_size(px(text::LABEL))
                    .child(format!("→ {}: {}", l.to, l.why))
                    .into_any_element()
            })
            .collect();
        let cards: Vec<AnyElement> = map
            .cards_for(&c.id)
            .into_iter()
            .enumerate()
            .map(|(i, card)| {
                v_flex()
                    .gap(px(2.))
                    .child(crate::md::keyed(
                        SharedString::from(format!("study-map-cq-{v}-{i}")),
                        format!("**{}** {}", t!("study-card-question"), card.question),
                        None,
                        None,
                        px(text::LABEL),
                        false,
                        false,
                        None,
                        cx,
                    ))
                    .child(div().text_color(muted).child(crate::md::keyed(
                        SharedString::from(format!("study-map-ca-{v}-{i}")),
                        format!("**{}** {}", t!("study-card-answer"), card.answer),
                        None,
                        None,
                        px(text::LABEL),
                        false,
                        false,
                        None,
                        cx,
                    )))
                    .into_any_element()
            })
            .collect();
        let attempts: Vec<AnyElement> = map
            .attempts_for(&c.id)
            .into_iter()
            .map(|a| {
                let outcome = match a.outcome {
                    Outcome::Solved => t!("study-outcome-solved"),
                    Outcome::SolvedWithHints => t!("study-outcome-hints"),
                    Outcome::MovedOn => t!("study-outcome-moved-on"),
                    Outcome::GaveUp => t!("study-outcome-gave-up"),
                    Outcome::NotYet => t!("study-outcome-not-yet"),
                    Outcome::Other => String::new(),
                };
                let mut line = vec![a.date.clone(), outcome];
                if let Some(r) = a.rung {
                    line.push(t!("study-attempt-hint", rung = u32::from(r)));
                }
                if let Some(m) = &a.miss {
                    line.push(m.clone());
                }
                if !a.note.is_empty() {
                    line.push(a.note.clone());
                }
                div()
                    .text_size(px(text::LABEL))
                    .child(
                        line.into_iter()
                            .filter(|s| !s.is_empty())
                            .collect::<Vec<_>>()
                            .join(" · "),
                    )
                    .into_any_element()
            })
            .collect();
        let ws = self.workspace.read(cx);
        let sessions: Vec<AnyElement> = c
            .from
            .iter()
            .filter_map(|id| ws.thread(id).map(|t| (id.clone(), t.title.clone())))
            .enumerate()
            .map(|(i, (id, title))| {
                h_flex()
                    .id(("study-claim-session", i))
                    .test_support()
                    .gap(px(6.))
                    .text_size(px(text::LABEL))
                    .cursor_pointer()
                    .hover(|s| s.text_color(theme.foreground))
                    .text_color(muted)
                    .child(Icon::new(L::MessageSquare).size(px(12.)))
                    .child(div().truncate().child(title))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let id = id.clone();
                        this.workspace
                            .update(cx, |ws, cx| ws.navigate(Route::Thread(id), cx))
                    }))
                    .into_any_element()
            })
            .collect();
        let (fill, ring) = constellation::dot_colors(mark, cx);
        v_flex()
            .id("study-claim-detail")
            .test_support()
            .flex_none()
            .w(px(PANEL))
            .h_full()
            .overflow_y_scroll()
            .p(px(16.))
            .gap(px(6.))
            .border_l_1()
            .border_color(theme.foreground.opacity(0.08))
            .child(
                h_flex()
                    .gap(px(8.))
                    .child(
                        div()
                            .size(px(9.))
                            .rounded_full()
                            .bg(fill)
                            .border_1()
                            .border_color(ring),
                    )
                    .child(
                        div()
                            .text_size(px(text::LABEL))
                            .text_color(muted)
                            .child(format!("{} · {memory}", c.id)),
                    ),
            )
            .child(crate::md::keyed(
                SharedString::from(format!("study-map-claim-{v}")),
                c.text.clone(),
                None,
                None,
                px(text::BODY),
                false,
                false,
                None,
                cx,
            ))
            .when(!rests.is_empty(), |el| {
                el.child(label(t!("study-idea-rests-on"))).children(rests)
            })
            .when(!leads.is_empty(), |el| {
                el.child(label(t!("study-idea-leads-to"))).children(leads)
            })
            .when(!cards.is_empty(), |el| {
                el.child(label(t!("study-idea-cards"))).children(cards)
            })
            .when(!attempts.is_empty(), |el| {
                el.child(label(t!("study-idea-practice")))
                    .children(attempts)
            })
            .when(!sessions.is_empty(), |el| {
                el.child(label(t!("study-idea-taught-in")))
                    .children(sessions)
            })
            .child(
                h_flex().pt(px(12.)).child(
                    Button::new("study-claim-practise")
                        .outline()
                        .small()
                        .icon(Icon::new(L::Repeat))
                        .label(t!("study-idea-practise"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.picked = vec![v];
                            this.practise_picked(cx)
                        })),
                ),
            )
            .into_any_element()
    }

    /// With nothing selected: what the dots mean.
    fn legend(&self, cx: &App) -> AnyElement {
        let theme = cx.theme();
        let item = |mark: Mark| {
            let (fill, ring) = constellation::dot_colors(mark, cx);
            h_flex()
                .gap(px(6.))
                .child(
                    div()
                        .size(px(8.))
                        .rounded_full()
                        .bg(fill)
                        .border_1()
                        .border_color(ring),
                )
                .child(mark.label())
        };
        h_flex()
            .id("study-map-legend")
            .test_support()
            .px(px(PAD))
            .pb(px(16.))
            .gap(px(16.))
            .flex_wrap()
            .text_size(px(text::LABEL))
            .text_color(theme.muted_foreground)
            .child(item(Mark::Solid(1.)))
            .child(item(Mark::Learning))
            .child(item(Mark::New))
            .child(item(Mark::Due))
            .child(item(Mark::Bare))
            .child(div().flex_1())
            .child(t!("study-map-legend-how"))
            .into_any_element()
    }

    pub fn render_page(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let header = self.header(cx);
        let body = match self.map.clone() {
            Some(map) if !map.claims.is_empty() => {
                let detail = self
                    .selected
                    .filter(|v| *v < map.claims.len())
                    .map(|v| self.detail(&map, v, cx));
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .items_start()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .child(self.trail(&map, cx)),
                    )
                    .children(detail)
                    .into_any_element()
            }
            _ if !self.loaded => div().flex_1().into_any_element(),
            _ => div()
                .id("study-map-empty")
                .test_support()
                .flex_1()
                .p(px(PAD))
                .text_color(cx.theme().muted_foreground)
                .child(t!("study-map-empty"))
                .into_any_element(),
        };
        v_flex()
            .id("study-map-page")
            .test_support()
            .track_focus(&self.focus)
            .key_context("StudyMap")
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, _, cx| {
                if ev.keystroke.key == "escape" {
                    if this.selected.take().is_none() {
                        this.workspace
                            .update(cx, |ws, cx| ws.navigate(Route::Study, cx));
                    }
                    cx.notify();
                    cx.stop_propagation();
                }
            }))
            .size_full()
            .child(header)
            .child(self.legend(cx))
            .child(body)
            .into_any_element()
    }
}

/// How the trail fits its room: left to right with cards as wide as fit (between the two
/// widths), or, when that would still run past the room's width, top to bottom when that fits
/// the width better.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Fit {
    down: bool,
    node_w: f32,
    width: f32,
    height: f32,
}

impl Fit {
    fn of(ranks: usize, slots: usize, room: Size<Pixels>) -> Fit {
        let (ranks, slots) = (ranks.max(1) as f32, slots.max(1) as f32);
        let (room_w, room_h) = (f32::from(room.width), f32::from(room.height));
        let across = |per: f32, gap: f32, count: f32| PAD * 2. + count * (per + gap) - gap;
        let width_for = |count: f32, gap: f32| {
            if room_w <= 0. {
                NODE_W
            } else {
                ((room_w - PAD * 2. + gap) / count - gap).clamp(NODE_MIN_W, NODE_W)
            }
        };
        let w = width_for(ranks, GAP_X);
        let flat = Fit {
            down: false,
            node_w: w,
            width: across(w, GAP_X, ranks),
            height: across(NODE_H, GAP_Y, slots),
        };
        if room_w <= 0. || flat.width <= room_w {
            return flat;
        }
        let w = width_for(slots, GAP_ACROSS);
        let tall = Fit {
            down: true,
            node_w: w,
            width: across(w, GAP_ACROSS, slots),
            height: across(NODE_H, GAP_DOWN, ranks),
        };
        // Top to bottom when it fits the width (scrolling down is the page's own way) or at
        // least spills less than left to right would.
        if tall.width <= room_w || tall.width < flat.width && tall.height <= room_h.max(flat.height)
        {
            tall
        } else {
            flat
        }
    }
}

impl Render for MapPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.render_page(window, cx)
    }
}

#[cfg(test)]
mod tests {
    use super::{Fit, NODE_MIN_W, NODE_W};
    use gpui_kit::{px, size};

    #[test]
    fn a_short_trail_runs_left_to_right_at_full_width() {
        let fit = Fit::of(3, 2, size(px(1000.), px(700.)));
        assert!(!fit.down);
        assert_eq!(fit.node_w, NODE_W);
        assert!(fit.width <= 1000.);
    }

    #[test]
    fn a_long_trail_narrows_its_cards_to_fit() {
        let fit = Fit::of(4, 2, size(px(900.), px(700.)));
        assert!(!fit.down);
        assert!(fit.node_w < NODE_W && fit.node_w >= NODE_MIN_W);
        assert!(fit.width <= 900. + 0.5);
    }

    #[test]
    fn a_deep_trail_in_a_narrow_room_runs_top_to_bottom() {
        let fit = Fit::of(5, 3, size(px(640.), px(760.)));
        assert!(fit.down);
        assert!(fit.width <= 640.);
    }

    #[test]
    fn before_the_first_layout_it_draws_at_full_width() {
        let fit = Fit::of(5, 3, size(px(0.), px(0.)));
        assert!(!fit.down);
        assert_eq!(fit.node_w, NODE_W);
    }
}
