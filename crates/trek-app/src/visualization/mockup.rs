//! Interface mockups: a tree of semantic UI parts drawn in Trek's own controls, optionally
//! inside a device's chrome. Images are placeholders by design: nothing is ever loaded.

use super::{Frame, Look, tone};
use crate::scale::{radius, text};
use gpui_kit::component::{ActiveTheme as _, Icon, StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::cell::Cell;
use trek_core::visualization::{
    MockDevice, MockNode, MockNodeKind, SemanticTone, progress_fraction,
};

use crate::assets::Lucide;
use crate::fluent::{self, ControlExt as _};

struct Mock<'a> {
    frame: &'a Frame,
    look: Look,
    /// The window's background: what a device's screen shows.
    screen: Hsla,
    frames: Cell<usize>,
}

pub(super) fn mockup(nodes: &[MockNode], frame: &Frame, cx: &App) -> AnyElement {
    let look = frame.look.clone();
    let m = Mock {
        frame,
        look: look.clone(),
        screen: cx.theme().background,
        frames: Cell::new(0),
    };
    let framed = nodes.iter().any(|n| n.kind == MockNodeKind::Frame);
    let body = v_flex().w_full().gap_3().children(m.each(nodes, cx));
    if framed {
        // Devices stand on the inset surface, like artboards.
        super::inset(&look)
            .id(frame.id("mockup", 0))
            .test_support()
            .w_full()
            .p(px(if frame.narrow() { 12. } else { 24. }))
            .bg(look.inset.opacity(1.).blend(look.fg.opacity(0.012)))
            .child(body.items_center())
            .into_any_element()
    } else {
        v_flex()
            .id(frame.id("mockup", 0))
            .test_support()
            .w_full()
            .p_3()
            .rounded(px(fluent::surface(radius::CARD)))
            .border_1()
            .border_color(look.hairline)
            .bg(m.screen)
            .child(body)
            .into_any_element()
    }
}

/// Up to two initials from a name.
fn initials(name: &str) -> String {
    name.split_whitespace()
        .filter_map(|w| w.chars().find(|c| c.is_alphanumeric()))
        .take(2)
        .flat_map(char::to_uppercase)
        .collect()
}

/// Which of `nodes`, side by side, are buttons that stand back: one main button, the way an
/// interface has one. A button that takes back or puts off is never it, nor one beside another
/// marked as the main one.
fn standing_back(nodes: &[MockNode]) -> Vec<bool> {
    const BACK: &[&str] = &[
        "back", "cancel", "close", "decline", "discard", "dismiss", "later", "no", "not now",
        "skip",
    ];
    let button = |n: &MockNode| n.kind == MockNodeKind::Button;
    let mut main = nodes
        .iter()
        .any(|n| button(n) && n.tone == Some(SemanticTone::Accent));
    nodes
        .iter()
        .map(|n| {
            if !button(n) || n.tone.is_some() {
                return false;
            }
            let says = n.text.as_deref().unwrap_or_default().trim().to_lowercase();
            let back = main || BACK.contains(&says.as_str());
            main |= !back;
            back
        })
        .collect()
}

/// What a page is headed with: the first words in it. A list of places has none of its own.
fn heading(page: &MockNode) -> Option<&str> {
    if page.kind == MockNodeKind::Nav {
        return None;
    }
    let first = || page.children.first().and_then(heading);
    page.text.as_deref().or_else(first)
}

/// It fills the width it's given, rather than keeping its own.
fn fills(kind: MockNodeKind) -> bool {
    use MockNodeKind as K;
    matches!(
        kind,
        K::Row
            | K::Column
            | K::Card
            | K::List
            | K::Nav
            | K::Tabs
            | K::Frame
            | K::Input
            | K::Toggle
            | K::Progress
            | K::Image
            | K::Metric
    )
}

impl Mock<'_> {
    fn each(&self, nodes: &[MockNode], cx: &App) -> Vec<AnyElement> {
        nodes
            .iter()
            .zip(standing_back(nodes))
            .map(|(child, back)| self.node(child, back, cx))
            .collect()
    }

    fn color(&self, node: &MockNode, cx: &App) -> Hsla {
        match node.tone {
            // The main button and what's on, in the colour Trek's own have.
            None | Some(SemanticTone::Accent) => cx.theme().primary,
            given => tone(given, cx),
        }
    }

    /// What stands side by side. Parts that fill share the width; a line of words takes what the
    /// controls beside it leave; and a list of places to go, beside a page, is its sidebar.
    fn row(&self, node: &MockNode, children: Vec<AnyElement>, cx: &App) -> AnyElement {
        let any_fills = node.children.iter().any(|n| fills(n.kind));
        let controls = node
            .children
            .iter()
            .any(|n| matches!(n.kind, MockNodeKind::Button | MockNodeKind::Badge));
        // Beside a button or an avatar it's a bar across the top instead.
        let page = |n: &MockNode| {
            !matches!(
                n.kind,
                MockNodeKind::Nav
                    | MockNodeKind::Button
                    | MockNodeKind::Badge
                    | MockNodeKind::Avatar
                    | MockNodeKind::Input
                    | MockNodeKind::Text
                    | MockNodeKind::Toggle
                    | MockNodeKind::Divider
            )
        };
        let paged = node.children.iter().any(page);
        let side = |i: usize| paged && node.children[i].kind == MockNodeKind::Nav;
        let sidebar = (0..node.children.len()).any(side);
        h_flex()
            .w_full()
            .map(|el| {
                if any_fills {
                    el.items_stretch()
                } else {
                    el.items_center()
                }
            })
            .gap(px(if sidebar { 16. } else { 8. }))
            .when(!sidebar || self.frame.narrow(), |el| el.flex_wrap())
            .children(children.into_iter().enumerate().map(|(i, el)| {
                let child = &node.children[i];
                if side(i) {
                    self.sidebar(child, &node.children, cx)
                } else if child.kind == MockNodeKind::Image
                    && matches!(child.value.as_deref(), Some("square" | "tall"))
                {
                    el
                } else if fills(child.kind) {
                    div()
                        .flex()
                        .flex_1()
                        .min_w(px(if child.kind == MockNodeKind::Metric {
                            88.
                        } else {
                            140.
                        }))
                        .child(el)
                        .into_any_element()
                } else if child.kind == MockNodeKind::Text && controls {
                    div().flex_1().min_w(px(48.)).child(el).into_any_element()
                } else {
                    el
                }
            }))
            .into_any_element()
    }

    /// Places to go down the side of a page: the one it says is open, or the one the page beside
    /// it is headed with, or the first.
    fn sidebar(&self, node: &MockNode, row: &[MockNode], cx: &App) -> AnyElement {
        let look = &self.look;
        let place = |n: &MockNode| n.kind == MockNodeKind::Text;
        let open = node
            .children
            .iter()
            .position(|n| place(n) && node.value.is_some() && n.text == node.value)
            .or_else(|| {
                let head = row.iter().find_map(heading)?;
                (node.children.iter()).position(|n| place(n) && n.text.as_deref() == Some(head))
            })
            .or_else(|| node.children.iter().position(place));
        let narrow = self.frame.narrow();
        v_flex()
            .flex_none()
            .gap(px(2.))
            // Beside the page, or in a narrow column over it.
            .when(!narrow, |el| {
                el.w(px(148.))
                    .pr(px(12.))
                    .border_r_1()
                    .border_color(look.hairline)
            })
            .when(narrow, |el| {
                el.w_full()
                    .pb(px(8.))
                    .border_b_1()
                    .border_color(look.hairline)
            })
            .when_some(node.text.clone(), |el, title| {
                el.child(
                    div()
                        .px(px(8.))
                        .pb(px(4.))
                        .truncate()
                        .text_size(px(text::META))
                        .font_medium()
                        .text_color(look.muted)
                        .child(title),
                )
            })
            .children(node.children.iter().enumerate().map(|(i, child)| {
                if child.kind != MockNodeKind::Text {
                    return self.node(child, false, cx);
                }
                let on = Some(i) == open;
                div()
                    .h(px(26.))
                    .px(px(8.))
                    .flex()
                    .items_center()
                    .rounded(px(fluent::control(radius::CONTROL)))
                    .when(on, |el| el.bg(look.fg.opacity(0.07)).font_medium())
                    .text_size(px(text::LABEL))
                    .text_color(if on { look.fg } else { look.muted })
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .child(child.text.clone().unwrap_or_default()),
                    )
                    .into_any_element()
            }))
            .into_any_element()
    }

    /// A node and what's in it. Its children are built here, before `part`: this small frame is
    /// the only one that repeats for each level, where `part`'s, with a builder for every kind,
    /// would take a small stack (a test's, the main one on Windows) with it.
    fn node(&self, node: &MockNode, back: bool, cx: &App) -> AnyElement {
        let el = self.part(node, back, self.each(&node.children, cx), cx);
        // Controls keep their own width in a column instead of stretching across it.
        match node.kind {
            MockNodeKind::Button | MockNodeKind::Badge | MockNodeKind::Avatar => {
                h_flex().child(el).into_any_element()
            }
            _ => el,
        }
    }

    fn part(&self, node: &MockNode, back: bool, children: Vec<AnyElement>, cx: &App) -> AnyElement {
        let look = &self.look;
        let text = node.text.clone().unwrap_or_default();
        match node.kind {
            MockNodeKind::Frame => self.device(node, children, cx),
            MockNodeKind::Row => self.row(node, children, cx),
            MockNodeKind::Column => v_flex()
                .w_full()
                .gap_2()
                .children(children)
                .into_any_element(),
            MockNodeKind::Card => v_flex()
                .w_full()
                .min_w_0()
                .gap_2()
                .p_3()
                .rounded(px(fluent::surface(radius::CARD)))
                .border_1()
                .border_color(look.hairline)
                .bg(look.fg.opacity(if look.dark { 0.03 } else { 0.015 }))
                .when(node.text.is_some(), |el| {
                    el.child(
                        div()
                            .font_medium()
                            .text_size(px(text::BODY))
                            .text_color(look.fg)
                            .child(text),
                    )
                })
                .children(children)
                .into_any_element(),
            MockNodeKind::List => v_flex()
                .w_full()
                .gap(px(6.))
                .when(node.text.is_some(), |el| {
                    el.child(
                        div()
                            .px_1()
                            .text_size(px(text::META))
                            .font_medium()
                            .text_color(look.muted)
                            .child(text),
                    )
                })
                .child(
                    v_flex()
                        .w_full()
                        .rounded(px(fluent::surface(radius::BUTTON)))
                        .border_1()
                        .border_color(look.hairline)
                        .overflow_hidden()
                        .children(node.children.iter().zip(children).enumerate().map(
                            |(i, (child, el))| {
                                h_flex()
                                    .w_full()
                                    .gap_2()
                                    .px_3()
                                    .py(px(9.))
                                    .when(i > 0, |el| el.border_t_1().border_color(look.grid))
                                    .child(div().flex_1().min_w_0().child(el))
                                    .when(matches!(child.kind, MockNodeKind::Text), |el| {
                                        el.child(
                                            Icon::new(gpui_kit::component::IconName::ChevronRight)
                                                .size(px(12.))
                                                .text_color(look.muted.opacity(0.7)),
                                        )
                                    })
                            },
                        )),
                )
                .into_any_element(),
            MockNodeKind::Nav => h_flex()
                .w_full()
                .h(px(42.))
                .px_3()
                .gap_3()
                .border_b_1()
                .border_color(look.hairline)
                .when(node.text.is_some(), |el| {
                    el.child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_size(px(text::BODY))
                            .font_semibold()
                            .text_color(look.fg)
                            .child(text),
                    )
                })
                .child(div().flex_1())
                .children(node.children.iter().zip(children).map(|(child, el)| {
                    match child.kind {
                        MockNodeKind::Text => div()
                            .min_w_0()
                            .truncate()
                            .text_size(px(text::LABEL))
                            .text_color(if node.value.is_some() && child.text == node.value {
                                look.fg
                            } else {
                                look.muted
                            })
                            .child(child.text.clone().unwrap_or_default())
                            .into_any_element(),
                        _ => el,
                    }
                }))
                .into_any_element(),
            MockNodeKind::Tabs => {
                let active = node
                    .value
                    .clone()
                    .or_else(|| node.children.first().and_then(|c| c.text.clone()));
                let accent = self.color(node, cx);
                h_flex()
                    .w_full()
                    .gap(px(18.))
                    .border_b_1()
                    .border_color(look.hairline)
                    .children(node.children.iter().map(|tab| {
                        let label = tab.text.clone().unwrap_or_default();
                        let on = active.as_ref() == Some(&label);
                        v_flex()
                            .min_w_0()
                            .gap(px(7.))
                            .pt(px(4.))
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(text::LABEL))
                                    .when(on, |el| el.font_medium())
                                    .text_color(if on { look.fg } else { look.muted })
                                    .child(label),
                            )
                            .child(div().h(px(2.)).rounded_t(px(radius::TAG)).bg(if on {
                                accent
                            } else {
                                gpui_kit::transparent_black()
                            }))
                    }))
                    .into_any_element()
            }
            MockNodeKind::Text => div()
                .text_size(px(text::LABEL))
                .line_height(relative(1.45))
                .text_color(look.fg.opacity(0.88))
                .child(text)
                .into_any_element(),
            MockNodeKind::Metric => v_flex()
                .flex_1()
                .min_w(px(104.))
                .gap(px(2.))
                .child(
                    div()
                        .text_size(px(text::META))
                        .text_color(look.muted)
                        .child(text),
                )
                .child(
                    div()
                        .text_size(px(text::DISPLAY_S))
                        .font_semibold()
                        .text_color(if node.tone.is_some() {
                            self.color(node, cx)
                        } else {
                            look.fg
                        })
                        .child(node.value.clone().unwrap_or_default()),
                )
                .into_any_element(),
            MockNodeKind::Button => {
                let color = self.color(node, cx);
                let neutral = back || node.tone == Some(SemanticTone::Neutral);
                let primary = !neutral && matches!(node.tone, None | Some(SemanticTone::Accent));
                h_flex()
                    .max_w_full()
                    .justify_center()
                    .px(px(12.))
                    .h(px(30.))
                    .rounded(px(fluent::control(radius::BUTTON)))
                    .text_size(px(text::LABEL))
                    .font_medium()
                    .when(primary, |el| {
                        el.bg(color)
                            .text_color(cx.theme().primary_foreground)
                            .shadow(fluent::card_shadow(vec![BoxShadow {
                                color: color.opacity(0.3),
                                offset: point(px(0.), px(1.)),
                                blur_radius: px(3.),
                                spread_radius: px(0.),
                                inset: false,
                            }]))
                    })
                    .when(neutral, |el| {
                        el.border_1()
                            .border_color(look.fg.opacity(0.16))
                            .text_color(look.fg)
                    })
                    .when(!primary && !neutral, |el| {
                        el.bg(color.opacity(0.12)).text_color(color)
                    })
                    .child(div().min_w_0().truncate().child(text))
                    .into_any_element()
            }
            MockNodeKind::Badge => {
                let color = tone(node.tone.or(Some(SemanticTone::Neutral)), cx);
                h_flex()
                    .max_w_full()
                    .gap(px(5.))
                    .px(px(8.))
                    .h(px(20.))
                    .rounded_control()
                    .bg(color.opacity(0.12))
                    .text_size(px(text::META))
                    .font_medium()
                    .text_color(color)
                    .child(div().flex_none().size(px(5.)).rounded_full().bg(color))
                    .child(div().min_w_0().truncate().child(text))
                    .into_any_element()
            }
            MockNodeKind::Divider => div()
                .w_full()
                .h(px(1.))
                .bg(look.hairline)
                .into_any_element(),
            MockNodeKind::Input => {
                let typed = node.value.clone();
                let says = text.to_lowercase();
                let searches = ["search", "find", "filter"]
                    .iter()
                    .any(|word| says.starts_with(word));
                v_flex()
                    .w_full()
                    .gap(px(4.))
                    .when(typed.is_some(), |el| {
                        el.child(
                            div()
                                .text_size(px(text::META))
                                .text_color(look.muted)
                                .child(text.clone()),
                        )
                    })
                    .child(
                        h_flex()
                            .w_full()
                            .h(px(32.))
                            .px(px(10.))
                            .gap(px(8.))
                            .rounded(px(fluent::control(radius::BUTTON)))
                            .border_1()
                            .border_color(match node.tone {
                                Some(_) => self.color(node, cx).opacity(0.7),
                                None => look.fg.opacity(0.14),
                            })
                            .bg(self.screen)
                            .when(searches, |el| {
                                el.child(
                                    Icon::new(gpui_kit::component::IconName::Search)
                                        .size(px(13.))
                                        .text_color(look.muted),
                                )
                            })
                            .child(match typed {
                                Some(v) => div()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(px(text::LABEL))
                                    .text_color(look.fg)
                                    .child(v),
                                None => div()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(px(text::LABEL))
                                    .text_color(look.muted.opacity(0.8))
                                    .child(text),
                            }),
                    )
                    .into_any_element()
            }
            MockNodeKind::Toggle => {
                let on = node.value.as_deref() == Some("on");
                let accent = matches!(node.tone, None | Some(SemanticTone::Accent));
                let color = self.color(node, cx);
                h_flex()
                    .w_full()
                    .justify_between()
                    .gap_3()
                    .child(
                        div()
                            .min_w_0()
                            .text_size(px(text::BODY))
                            .text_color(look.fg)
                            .child(text),
                    )
                    .child(
                        div()
                            .flex_none()
                            .w(px(34.))
                            .h(px(20.))
                            .p(px(2.))
                            .rounded_full()
                            .bg(if on { color } else { look.fg.opacity(0.16) })
                            .flex()
                            .when(on, |el| el.justify_end())
                            .child(
                                div()
                                    .size(px(16.))
                                    .rounded_full()
                                    // The accent may itself be near white.
                                    .bg(if on && accent {
                                        cx.theme().primary_foreground
                                    } else {
                                        gpui_kit::white()
                                    })
                                    .shadow(fluent::card_shadow(vec![BoxShadow {
                                        color: gpui_kit::black().opacity(0.25),
                                        offset: point(px(0.), px(1.)),
                                        blur_radius: px(2.),
                                        spread_radius: px(0.),
                                        inset: false,
                                    }])),
                            ),
                    )
                    .into_any_element()
            }
            MockNodeKind::Progress => {
                let value = node.value.clone().unwrap_or_default();
                let frac = progress_fraction(&value).unwrap_or(0.) as f32 * self.frame.arrive(0, 1);
                let color = self.color(node, cx);
                v_flex()
                    .w_full()
                    .gap(px(6.))
                    .child(
                        h_flex()
                            .justify_between()
                            .child(
                                div()
                                    .min_w_0()
                                    .text_size(px(text::LABEL))
                                    .text_color(look.fg)
                                    .child(text),
                            )
                            .child(
                                div()
                                    .font_features(crate::context_popover::figures())
                                    .text_size(px(text::META))
                                    .text_color(look.muted)
                                    .child(if value.ends_with('%') {
                                        value.clone()
                                    } else {
                                        format!("{value}%")
                                    }),
                            ),
                    )
                    .child(
                        div()
                            .w_full()
                            .h(px(6.))
                            .rounded_full()
                            .bg(look.fg.opacity(0.08))
                            .child(div().h_full().w(relative(frac)).rounded_full().bg(color)),
                    )
                    .into_any_element()
            }
            MockNodeKind::Avatar => {
                let color = match node.tone {
                    Some(_) => self.color(node, cx),
                    None => crate::palette::series(
                        text.bytes()
                            .fold(0usize, |h, b| h.wrapping_mul(31).wrapping_add(b as usize)),
                        cx,
                    ),
                };
                div()
                    .flex_none()
                    .size(px(28.))
                    .rounded_full()
                    .bg(look.gap.blend(color.opacity(0.28)))
                    .border_1()
                    .border_color(color.opacity(0.45))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(text::META))
                    .font_semibold()
                    .text_color(look.fg)
                    .child(initials(&text))
                    .into_any_element()
            }
            MockNodeKind::Image => {
                let (w, h): (Option<f32>, f32) = match node.value.as_deref() {
                    Some("square") => (Some(140.), 140.),
                    Some("tall") => (Some(130.), 190.),
                    _ => (None, 132.),
                };
                v_flex()
                    .when_some(w, |el, w| el.w(px(w)).flex_none())
                    .when(w.is_none(), |el| el.w_full())
                    .h(px(h))
                    .items_center()
                    .justify_center()
                    .gap(px(6.))
                    .rounded(px(fluent::surface(radius::BUTTON)))
                    .border_1()
                    .border_color(look.grid)
                    .bg(linear_gradient(
                        160.,
                        linear_color_stop(look.fg.opacity(0.07), 0.),
                        linear_color_stop(look.fg.opacity(0.025), 1.),
                    ))
                    .child(
                        Icon::new(Lucide::Image)
                            .size(px(20.))
                            .text_color(look.muted.opacity(0.7)),
                    )
                    .when(node.text.is_some(), |el| {
                        el.child(
                            div()
                                .px_2()
                                .truncate()
                                .text_size(px(text::META))
                                .text_color(look.muted)
                                .child(text),
                        )
                    })
                    .into_any_element()
            }
        }
    }

    fn device(&self, node: &MockNode, mut children: Vec<AnyElement>, cx: &App) -> AnyElement {
        let look = &self.look;
        let ix = self.frames.get();
        self.frames.set(ix + 1);
        let title = node.text.clone();
        let device = node.device.unwrap_or(MockDevice::Window);
        // Places to go at the foot of a phone's screen are its tab bar.
        let places = node.children.last().filter(|last| {
            device == MockDevice::Phone
                && node.children.len() > 1
                && last.kind == MockNodeKind::Nav
                && last.children.len() > 1
                && last.children.iter().all(|n| n.kind == MockNodeKind::Text)
                // A name that isn't one of the places has no room in it.
                && (last.text.is_none() || last.children.iter().any(|n| n.text == last.text))
        });
        if places.is_some() {
            children.pop();
        }
        let content = v_flex().w_full().gap_3().children(children);
        let shadow = fluent::flyout_shadow(
            vec![
                BoxShadow {
                    color: gpui_kit::black().opacity(if look.dark { 0.5 } else { 0.12 }),
                    offset: point(px(0.), px(12.)),
                    blur_radius: px(32.),
                    spread_radius: px(-8.),
                    inset: false,
                },
                BoxShadow {
                    color: gpui_kit::black().opacity(if look.dark { 0.4 } else { 0.06 }),
                    offset: point(px(0.), px(2.)),
                    blur_radius: px(6.),
                    spread_radius: px(0.),
                    inset: false,
                },
            ],
            cx,
        );
        let lights = || {
            h_flex()
                .gap(px(6.))
                .children([0xFF5F57u32, 0xFEBC2E, 0x28C840].map(|c| {
                    div()
                        .size(px(10.))
                        .rounded_full()
                        .bg(Hsla::from(rgb(c)).opacity(if look.dark { 0.85 } else { 1. }))
                }))
        };
        let el = match device {
            MockDevice::Phone | MockDevice::Tablet => {
                let phone = device == MockDevice::Phone;
                let status = h_flex()
                    .w_full()
                    .h(px(if phone { 34. } else { 26. }))
                    .px(px(if phone { 24. } else { 18. }))
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(text::LABEL))
                            .font_semibold()
                            .text_color(look.fg)
                            .child("9:41"),
                    )
                    .child(
                        h_flex()
                            .gap(px(4.))
                            .child(
                                Icon::new(Lucide::SignalHigh)
                                    .size(px(12.))
                                    .text_color(look.fg),
                            )
                            .child(Icon::new(Lucide::Wifi).size(px(12.)).text_color(look.fg))
                            .child(
                                Icon::new(gpui_kit::component::IconName::BatteryFull)
                                    .size(px(14.))
                                    .text_color(look.fg),
                            ),
                    );
                let screen = v_flex()
                    .relative()
                    .w_full()
                    .min_h(px(if phone { 440. } else { 300. }))
                    // scale: ok, a device's screen
                    .rounded(px(if phone { 30. } else { 14. }))
                    .bg(self.screen)
                    .overflow_hidden()
                    // In a narrow column it would run into the time.
                    .when(phone && !self.frame.narrow(), |el| {
                        el.child(
                            div()
                                .absolute()
                                .top(px(10.))
                                .left_0()
                                .right_0()
                                .flex()
                                .justify_center()
                                .child(
                                    div()
                                        .w(px(86.))
                                        .h(px(24.))
                                        .rounded_full()
                                        .bg(gpui_kit::black()),
                                ),
                        )
                    })
                    .child(status)
                    .child(
                        v_flex()
                            .flex_1()
                            .w_full()
                            .px(px(16.))
                            .pt(px(8.))
                            .pb(px(12.))
                            .gap_3()
                            .when_some(title, |el, title| {
                                el.child(
                                    div()
                                        .text_size(px(text::DISPLAY_S))
                                        .font_semibold()
                                        .text_color(look.fg)
                                        .child(title),
                                )
                            })
                            .child(content),
                    )
                    .when_some(places, |el, places| {
                        let named = |at: &Option<String>| {
                            let mut its = places.children.iter();
                            its.position(|n| at.is_some() && n.text == *at)
                        };
                        let open = named(&places.value).or_else(|| named(&places.text));
                        el.child(
                            h_flex()
                                .w_full()
                                .h(px(40.))
                                .px(px(10.))
                                .border_t_1()
                                .border_color(look.hairline)
                                .children(places.children.iter().enumerate().map(|(i, place)| {
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .truncate()
                                        .text_center()
                                        .text_size(px(text::META))
                                        .font_medium()
                                        .text_color(if i == open.unwrap_or(0) {
                                            cx.theme().primary
                                        } else {
                                            look.muted
                                        })
                                        .child(place.text.clone().unwrap_or_default())
                                })),
                        )
                    })
                    .when(phone, |el| {
                        el.child(
                            h_flex()
                                .w_full()
                                .h(px(20.))
                                .justify_center()
                                .items_center()
                                .child(
                                    div()
                                        .w(px(108.))
                                        .h(px(4.))
                                        .rounded_full()
                                        .bg(look.fg.opacity(0.35)),
                                ),
                        )
                    });
                div()
                    .w_full()
                    .max_w(px(if phone { 296. } else { 560. }))
                    .p(px(if phone { 7. } else { 10. }))
                    // scale: ok, a device's frame
                    .rounded(px(if phone { 38. } else { 24. }))
                    .border_1()
                    .border_color(look.fg.opacity(if look.dark { 0.16 } else { 0.14 }))
                    .bg(if look.dark {
                        look.fg.opacity(0.07)
                    } else {
                        gpui_kit::black().opacity(0.82)
                    })
                    .shadow(shadow)
                    .child(screen)
            }
            MockDevice::Browser | MockDevice::Window => {
                let browser = device == MockDevice::Browser;
                let bar = h_flex()
                    .w_full()
                    .h(px(if browser { 38. } else { 32. }))
                    // scale: ok, inside the frame's edge: clipping is square
                    .rounded_t(px(fluent::surface(radius::CARD) - 1.))
                    .px(px(12.))
                    .gap(px(12.))
                    .border_b_1()
                    .border_color(look.hairline)
                    .bg(look.fg.opacity(if look.dark { 0.04 } else { 0.03 }))
                    .child(lights())
                    .when(browser, |el| {
                        el.child(
                            Icon::new(gpui_kit::component::IconName::ChevronLeft)
                                .size(px(13.))
                                .text_color(look.muted.opacity(0.7)),
                        )
                        .child(
                            h_flex().flex_1().justify_center().child(
                                h_flex()
                                    .w_full()
                                    .max_w(px(340.))
                                    .h(px(24.))
                                    .px(px(10.))
                                    .gap(px(6.))
                                    .justify_center()
                                    .rounded(px(fluent::control(radius::BUTTON)))
                                    .bg(look.fg.opacity(0.06))
                                    .child(
                                        Icon::new(Lucide::Lock)
                                            .size(px(10.))
                                            .text_color(look.muted),
                                    )
                                    .child(
                                        div()
                                            .truncate()
                                            .text_size(px(text::META))
                                            .text_color(look.muted)
                                            .child(title.clone().unwrap_or_else(|| "app".into())),
                                    ),
                            ),
                        )
                        .child(div().w(px(46.)))
                    })
                    .when(!browser, |el| {
                        el.child(
                            div()
                                .flex_1()
                                .text_center()
                                .truncate()
                                .text_size(px(text::LABEL))
                                .font_medium()
                                .text_color(look.fg.opacity(0.8))
                                .child(title.clone().unwrap_or_default()),
                        )
                        // As wide as the lights, so the title is in the middle where it fits.
                        .when(!self.frame.narrow(), |el| el.child(div().w(px(46.))))
                    });
                v_flex()
                    .w_full()
                    .rounded(px(fluent::surface(radius::CARD)))
                    .border_1()
                    .border_color(look.fg.opacity(if look.dark { 0.14 } else { 0.12 }))
                    .bg(self.screen)
                    .shadow(shadow)
                    .overflow_hidden()
                    .child(bar)
                    .child(div().w_full().p(px(16.)).child(content))
            }
        };
        div()
            .id(self.frame.id("frame", ix))
            .test_support()
            .w_full()
            .flex()
            .justify_center()
            .child(el)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn avatars_show_initials() {
        assert_eq!(super::initials("Ada Lovelace"), "AL");
        assert_eq!(super::initials("grace"), "G");
        assert_eq!(super::initials("Jean-Luc Picard Third"), "JP");
    }

    #[test]
    fn a_page_is_headed_with_its_first_words() {
        let node = |json: &str| -> trek_core::visualization::MockNode {
            serde_json::from_str(json).unwrap()
        };
        let page = node(
            r#"{"kind":"column","children":[{"kind":"text","text":"Appearance"},{"kind":"toggle","text":"Dark"}]}"#,
        );
        assert_eq!(super::heading(&page), Some("Appearance"));
        let places = node(r#"{"kind":"nav","children":[{"kind":"text","text":"General"}]}"#);
        assert_eq!(super::heading(&places), None);
    }

    #[test]
    fn buttons_side_by_side_have_one_main_one() {
        let row = |json: &str| -> Vec<bool> {
            let nodes: Vec<trek_core::visualization::MockNode> =
                serde_json::from_str(json).unwrap();
            super::standing_back(&nodes)
        };
        assert_eq!(
            row(
                r#"[{"kind":"button","text":"Cancel"},{"kind":"button","text":"Save"},{"kind":"button","text":"Save as"}]"#
            ),
            [true, false, true]
        );
        assert_eq!(
            row(
                r#"[{"kind":"button","text":"Preview"},{"kind":"button","text":"Publish","tone":"accent"}]"#
            ),
            [true, false]
        );
        // Alone, it's the main one; and a tone that was given stays.
        assert_eq!(row(r#"[{"kind":"button","text":"Deploy"}]"#), [false]);
        assert_eq!(
            row(
                r#"[{"kind":"button","text":"Delete","tone":"negative"},{"kind":"text","text":"no"}]"#
            ),
            [false, false]
        );
    }
}
