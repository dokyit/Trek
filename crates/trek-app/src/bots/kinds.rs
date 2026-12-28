//! New bot before a kind is picked: the kinds in groups by when they work
//! (`trek_core::bots::When`), and beside them the one selected, who it is, what it does and when.
//! **Make this bot** opens its form (`BotsView::hire_view`). The two take the room of the list of
//! bots too, with **Bots** as the way back to it; where they don't both fit, the kinds have all
//! of it and the preview opens in their place.

use super::fold::LIST_W;
use super::{BotsView, Mood, caption, first_up, pal_image, portrait};
use crate::scale::{radius, text};
use crate::ui;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, IconName, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use trek_core::bots::{Avatar, ROLES, Role as Job, When, roles_when};
use trek_i18n::t;

/// From this wide, a kind's few words stand beside its title; under it below that.
const COLUMNS: f32 = 920.;
/// How wide the preview's words and button get.
const PREVIEW_W: f32 = 340.;
/// A window lower than this gets the preview's small character and margins.
const SHORT: f32 = 620.;
/// From this wide, the line under the kinds names what can be connected.
const CONNECT_W: f32 = 760.;
/// What a row scrolled to keeps clear of the list's edge: a group's name shows over its first.
const CLEAR: f32 = 40.;

/// The kind New bot starts on.
pub(super) fn first() -> &'static Job {
    &ROLES[0]
}

/// The kinds from top to bottom, as the arrow keys walk them.
fn listed() -> impl Iterator<Item = &'static Job> {
    When::ALL.into_iter().flat_map(roles_when)
}

/// The kind `key` goes to from `at`. The ends hold.
fn walked(at: &'static Job, key: &str) -> Option<&'static Job> {
    let all: Vec<&'static Job> = listed().collect();
    let ix = all.iter().position(|r| r.key == at.key)?;
    let to = match key {
        "up" => ix.saturating_sub(1),
        "down" => (ix + 1).min(all.len() - 1),
        "home" => 0,
        "end" => all.len() - 1,
        _ => return None,
    };
    Some(all[to])
}

#[derive(Clone)]
pub(super) struct Kinds {
    /// The keys are on the list (or on the preview in its place).
    pub(super) focus: FocusHandle,
    scroll: ScrollHandle,
    /// Where each row was drawn, from the start of what scrolls.
    rows: Rc<RefCell<HashMap<&'static str, Bounds<Pixels>>>>,
    /// The kind to bring on screen once the list is drawn again.
    wanted: Rc<Cell<Option<&'static str>>>,
}

impl Kinds {
    pub(super) fn new(cx: &mut App) -> Self {
        Self {
            focus: cx.focus_handle().tab_stop(true),
            scroll: ScrollHandle::new(),
            rows: Default::default(),
            wanted: Default::default(),
        }
    }

    /// Start at the top of the list.
    pub(super) fn to_top(&self) {
        self.wanted.set(None);
        self.scroll.set_offset(Point::default());
    }

    /// Bring `key`'s row on screen when the list, which isn't drawn now, is.
    pub(super) fn reveal_next(&self, key: &'static str) {
        self.wanted.set(Some(key));
    }

    /// Bring `key`'s row on screen, by as little as that takes.
    fn reveal(&self, key: &str) {
        let Some(row) = self.rows.borrow().get(key).copied() else {
            return;
        };
        let view = self.scroll.bounds();
        let row = row + view.origin + self.scroll.offset();
        let clear = px(CLEAR).min(((view.size.height - row.size.height) / 2.).max(px(0.)));
        let mut offset = self.scroll.offset();
        if row.top() - clear < view.top() {
            offset.y += view.top() - row.top() + clear;
        } else if row.bottom() + clear > view.bottom() {
            offset.y -= row.bottom() + clear - view.bottom();
        }
        offset.y = offset.y.clamp(-self.scroll.max_offset().y, px(0.));
        self.scroll.set_offset(offset);
    }
}

impl BotsView {
    /// New bot is open and no kind's form is.
    pub(super) fn picking_kind(&self) -> bool {
        self.hiring.as_ref().is_some_and(|h| h.role.is_none())
    }

    fn select_kind(&mut self, kind: &'static Job, cx: &mut Context<Self>) {
        if let Some(h) = self.hiring.as_mut() {
            h.kind = kind;
        }
        cx.notify();
    }

    /// Make this bot: the form of the kind selected.
    fn make_kind(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(kind) = self.hiring.as_ref().map(|h| h.kind) {
            self.hire_role(kind, window, cx);
            self.focus.focus(window, cx);
        }
    }

    /// Back to the bots, with nothing made.
    fn leave_kinds(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.hiring = None;
        self.fold.list = self.narrow();
        self.take_keys(window, cx);
        cx.notify();
    }

    /// Whether the preview is shown in the kinds' place.
    fn preview_alone(&self) -> bool {
        self.narrow() && self.hiring.as_ref().is_some_and(|h| h.preview)
    }

    fn show_preview(&mut self, show: bool, cx: &mut Context<Self>) {
        if let Some(h) = self.hiring.as_mut() {
            h.preview = show;
        }
        cx.notify();
    }

    fn kinds_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        // A button in here that has the keys presses itself. The list's rows have none to press:
        // a screen reader can put the keys on one.
        let alone = self.preview_alone();
        let ours = self.kinds.focus.is_focused(window)
            || (!alone && self.kinds.focus.contains_focused(window, cx));
        if event.keystroke.modifiers.modified() || !ours {
            return;
        }
        let Some(kind) = self.hiring.as_ref().map(|h| h.kind) else {
            return;
        };
        match event.keystroke.key.as_str() {
            "enter" if self.narrow() && !alone => self.show_preview(true, cx),
            "enter" => self.make_kind(window, cx),
            "escape" if alone => self.show_preview(false, cx),
            "escape" if !self.workspace.read(cx).bots.bots.is_empty() => {
                self.leave_kinds(window, cx)
            }
            key => {
                let Some(to) = walked(kind, key) else {
                    return;
                };
                self.select_kind(to, cx);
                match alone {
                    true => self.kinds.reveal_next(to.key),
                    false => self.kinds.reveal(to.key),
                }
            }
        }
        cx.stop_propagation();
    }

    pub(super) fn kinds_view(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(kind) = self.hiring.as_ref().map(|h| h.kind) else {
            return div().into_any_element();
        };
        let line = cx.theme().foreground.opacity(0.06);
        let narrow = self.narrow();
        let alone = self.preview_alone();
        let list = (!alone).then(|| self.kinds_list(kind, window, cx));
        let preview = (alone || !narrow).then(|| self.kind_preview(kind, window, cx));
        v_flex()
            .id("bots-hire")
            .test_support()
            .on_key_down(cx.listener(Self::kinds_key))
            // The keys stay on the list when the space around it is pressed.
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    if !window.default_prevented() {
                        this.kinds.focus.focus(window, cx);
                        window.prevent_default();
                    }
                }),
            )
            .flex_1()
            .min_w_0()
            .h_full()
            .min_h_0()
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .items_stretch()
                    .children(list)
                    .children(preview),
            )
            // Along the bottom of both. In the kinds' own list where that's all there is.
            .when(!narrow, |el| {
                el.child(
                    div()
                        .flex_none()
                        .w_full()
                        .px(self.form_margin())
                        .py(px(8.))
                        .border_t_1()
                        .border_color(line)
                        .child(self.have_a_bot(window, cx)),
                )
            })
            .into_any_element()
    }

    /// "Have a bot already?", and Connect.
    pub(super) fn have_a_bot(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let picking = self.picking_kind();
        let room = match picking {
            true => px(CONNECT_W) * (window.rem_size() / px(14.)).max(1.),
            // The form's own column, beside the list of bots.
            false => px(LIST_W + 640.),
        };
        let connect = Button::new("hire-connect")
            .small()
            .ghost()
            .label(if self.fold.width() >= room {
                t!("bot-connect-one")
            } else {
                t!("bot-connect-it")
            })
            .on_click(cx.listener(|this, _, window, cx| this.start_connecting(window, cx)));
        h_flex()
            .gap(px(6.))
            .child(caption(t!("bot-have-one"), cx))
            .child(match picking {
                true => connect.small(),
                false => connect.xsmall(),
            })
            .into_any_element()
    }

    fn kinds_list(
        &self,
        kind: &'static Job,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        let narrow = self.narrow();
        let side = self.form_margin();
        let none = self.workspace.read(cx).bots.bots.is_empty();
        let kinds = self.kinds.clone();
        let groups: Vec<AnyElement> = When::ALL
            .into_iter()
            .map(|when| {
                let rows: Vec<AnyElement> = roles_when(when)
                    .map(|r| self.kind_row(r, r.key == kind.key, window, cx))
                    .collect();
                v_flex()
                    .id(SharedString::from(format!("hire-group-{when:?}")))
                    .role(Role::Group)
                    .aria_label(match when.label() {
                        Some(label) => label.shown().into_owned(),
                        None => t!("bot-role-own"),
                    })
                    .w_full()
                    .gap(px(2.))
                    .map(|el| match when.label() {
                        Some(label) => el.pt(px(12.)).child(
                            div()
                                .px(px(12.))
                                .pb(px(4.))
                                .text_size(px(text::LABEL))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(theme.muted_foreground)
                                .child(label.shown().into_owned()),
                        ),
                        None => (el.mt(px(8.)).pt(px(12.)).border_t_1())
                            .border_color(theme.foreground.opacity(0.06)),
                    })
                    .children(rows)
                    .into_any_element()
            })
            .collect();
        v_flex()
            .id("hire-kinds-page")
            .test_support()
            .map(|el| match narrow {
                true => el.flex_1(),
                false => el
                    .w(relative(0.54))
                    .flex_none()
                    .border_r_1()
                    .border_color(theme.foreground.opacity(0.06)),
            })
            .min_w_0()
            .h_full()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.kinds.scroll)
            .child(
                v_flex()
                    .w_full()
                    .flex_none()
                    // A row's fill reaches past the words over it.
                    .px(side - px(12.))
                    .pt(px(if none { 24. } else { 16. }))
                    .pb(px(16.))
                    .when(!none, |el| {
                        el.child(
                            h_flex().pb(px(8.)).child(
                                Button::new("hire-back")
                                    .small()
                                    .ghost()
                                    .icon(IconName::ChevronLeft)
                                    .label(t!("sidebar-bots"))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.leave_kinds(window, cx)
                                    })),
                            ),
                        )
                    })
                    .child(
                        v_flex()
                            .px(px(12.))
                            .gap(px(4.))
                            .child(
                                div()
                                    .text_size(px(text::DISPLAY_S))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(t!("bot-new")),
                            )
                            .child(caption(t!("bot-kinds-note"), cx)),
                    )
                    .child(
                        v_flex()
                            .id("hire-kinds")
                            .test_support()
                            .track_focus(&self.kinds.focus)
                            .role(Role::ListBox)
                            .aria_label(t!("bot-kinds"))
                            .w_full()
                            .children(groups),
                    )
                    .when(narrow, |el| {
                        el.child(
                            div()
                                .mt(px(8.))
                                .pt(px(12.))
                                .px(px(12.))
                                .border_t_1()
                                .border_color(theme.foreground.opacity(0.06))
                                .child(self.have_a_bot(window, cx)),
                        )
                    })
                    // Last, so every row has said where it is.
                    .child(
                        canvas(
                            move |_, window, cx| {
                                if let Some(key) = kinds.wanted.take() {
                                    kinds.reveal(key);
                                    window.defer(cx, |window, _| window.refresh());
                                }
                            },
                            |_, _, _, _| {},
                        )
                        .absolute()
                        .size_0(),
                    ),
            )
            .into_any_element()
    }

    fn kind_row(
        &self,
        r: &'static Job,
        on: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        let columns = self.fold.width() >= px(COLUMNS);
        let starter = r.key == first().key;
        let all = listed().count();
        let place = listed().position(|k| k.key == r.key).unwrap_or(0) + 1;
        // The keys are on the list, and it's the keyboard that put them there.
        let ringed = on && self.kinds.focus.is_focused(window) && window.last_input_was_keyboard();
        let rows = self.kinds.rows.clone();
        let scroll = self.kinds.scroll.clone();
        let (role, what) = (r.title(), r.short());
        let title = div()
            .text_size(px(text::BODY))
            .font_weight(FontWeight::MEDIUM)
            .child(role.shown().into_owned());
        let short = div()
            .text_size(px(text::LABEL))
            .text_color(ui::muted_in(on, cx))
            .child(what.shown().into_owned());
        let badge = starter.then(|| {
            div()
                .id("hire-first")
                .test_support()
                .flex_none()
                .text_size(px(text::META))
                .text_color(ui::muted_in(on, cx))
                .child(t!("bot-kind-first"))
        });
        h_flex()
            .id(SharedString::from(format!("hire-role-{}", r.key)))
            .test_support()
            // The list is the one Tab stop; the arrow keys go between its rows.
            .focusable()
            .tab_stop(false)
            // Any press leaves the keys on the list, also one that isn't a click.
            .on_any_mouse_down(cx.listener(|this, _, window, cx| {
                this.kinds.focus.focus(window, cx);
                window.prevent_default();
            }))
            .role(Role::ListBoxOption)
            .aria_label(match starter {
                true => t!(
                    "bot-kind-first-row",
                    role = role.shown(),
                    what = what.shown()
                ),
                false => format!("{}: {}", role.shown(), what.shown()),
            })
            .aria_selected(on)
            .aria_position_in_set(place)
            .aria_size_of_set(all)
            .when(on && self.kinds.focus.is_focused(window), |el| {
                el.aria_active_descendant()
            })
            .relative()
            .w_full()
            .flex_none()
            .px(px(12.))
            .py(px(4.))
            .gap(px(12.))
            .rounded(px(crate::fluent::control(radius::BUTTON)))
            .cursor_pointer()
            .when(on, |el| el.bg(crate::ui::chosen_place(cx)))
            .when(!on, |el| {
                el.hover(|s| s.bg(theme.foreground.opacity(0.035)))
            })
            .when(ringed, |el| el.shadow(ui::focus_ring(cx)))
            .child(
                canvas(
                    move |bounds, _, _| {
                        rows.borrow_mut()
                            .insert(r.key, bounds - scroll.bounds().origin - scroll.offset());
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .top_0()
                .left_0()
                .size_full(),
            )
            .child(pal_image(r.pal, 32.))
            .map(|el| match columns {
                true => el
                    .child(title.w(px(136.)).flex_none())
                    .child(short.flex_1().min_w_0())
                    .children(badge),
                false => el.child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .child(
                            h_flex()
                                .flex_wrap()
                                .gap_x(px(8.))
                                .gap_y(px(2.))
                                .child(title)
                                .children(badge),
                        )
                        .child(short),
                ),
            })
            .on_click(cx.listener(move |this, _, window, cx| {
                this.kinds.focus.focus(window, cx);
                this.select_kind(r, cx);
                if this.narrow() {
                    this.show_preview(true, cx);
                }
            }))
            .into_any_element()
    }

    fn kind_preview(&self, r: &'static Job, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let alone = self.preview_alone();
        // In the smallest window "Make this bot" still shows without scrolling.
        let short = alone || window.viewport_size().height < px(SHORT);
        let line = theme.foreground.opacity(0.08);
        let title = r.title().shown().into_owned();
        let blurb = r.blurb().shown().into_owned();
        let runs = first_up(&r.runs().shown());
        let part = |label: String, words: String| {
            v_flex()
                .w_full()
                .gap(px(4.))
                .py(px(12.))
                .border_t_1()
                .border_color(line)
                .child(caption(label, cx))
                .child(div().text_size(px(text::BODY)).child(words))
        };
        let ringed =
            alone && self.kinds.focus.is_focused(window) && window.last_input_was_keyboard();
        let page = v_flex()
            .w_full()
            .min_h_full()
            .items_center()
            .justify_center()
            .px(self.form_margin())
            .pt(px(if short { 4. } else { 24. }))
            .pb(px(if short { 12. } else { 24. }))
            .child(
                v_flex()
                    .w_full()
                    .max_w(px(PREVIEW_W))
                    .items_center()
                    .child(portrait(
                        &Avatar::Pal(r.pal),
                        if short { 72. } else { 128. },
                        Mood::Idle,
                        0,
                    ))
                    .child(
                        div()
                            .pt(px(if short { 6. } else { 12. }))
                            .pb(px(if short { 12. } else { 16. }))
                            .text_size(px(text::DISPLAY_S))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_center()
                            .child(title.clone()),
                    )
                    .child(part(t!("bot-kind-does"), blurb.clone()))
                    .child(part(t!("bot-routine-when"), runs.clone()).border_b_1())
                    .child(
                        div().w_full().pt(px(16.)).pb(px(12.)).child(
                            div()
                                .w_full()
                                .relative()
                                // Enter presses it. Around it, since the button's fill would
                                // cover a ring drawn on its edge.
                                .when(ringed, |el| {
                                    el.child(
                                        div()
                                            .absolute()
                                            .top(px(-4.))
                                            .bottom(px(-4.))
                                            .left(px(-4.))
                                            .right(px(-4.))
                                            .rounded(px(crate::fluent::surface(radius::CARD)))
                                            .shadow(ui::focus_ring(cx)),
                                    )
                                })
                                .child(
                                    Button::new("hire-make")
                                        .small()
                                        .primary()
                                        .w_full()
                                        .label(t!("bot-kind-make"))
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.make_kind(window, cx)
                                        })),
                                ),
                        ),
                    )
                    .child(caption(t!("bot-kind-change"), cx)),
            );
        v_flex()
            // With the keys on it in a narrow window, it's what a screen reader is on.
            .id("hire-preview-pane")
            .role(Role::Group)
            .aria_label(t!("bot-kind-preview", role = &title))
            .flex_1()
            .min_w_0()
            .h_full()
            .min_h_0()
            .when(alone, |el| {
                el.track_focus(&self.kinds.focus).child(
                    h_flex()
                        .flex_none()
                        .px(self.form_margin() - px(12.))
                        .pt(px(12.))
                        .child(
                            Button::new("hire-kinds-back")
                                .small()
                                .ghost()
                                .icon(IconName::ChevronLeft)
                                .label(t!("bot-kinds-all"))
                                .on_click(
                                    cx.listener(|this, _, _, cx| this.show_preview(false, cx)),
                                ),
                        ),
                )
            })
            // Said when another kind is selected, after its row.
            .child(
                div()
                    .id("hire-preview-said")
                    .absolute()
                    .size_0()
                    .overflow_hidden()
                    .role(Role::Status)
                    .aria_live(gpui_kit::accesskit::Live::Polite)
                    .aria_value(t!("bot-kind-said", role = title, what = blurb, when = runs)),
            )
            .child(
                div()
                    .id("hire-preview")
                    .test_support()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_y_scroll()
                    .child(page),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{first, listed, walked};

    #[test]
    fn the_arrow_keys_walk_every_kind_in_the_order_listed() {
        let mut at = first();
        assert_eq!(at.key, "brief");
        let mut seen = vec![at.key];
        for _ in 1..listed().count() {
            at = walked(at, "down").expect("the next");
            seen.push(at.key);
        }
        assert_eq!(seen, listed().map(|r| r.key).collect::<Vec<_>>());
        assert_eq!(at.key, "own");
        assert_eq!(walked(at, "down").map(|r| r.key), Some("own"));
        assert_eq!(walked(at, "home").map(|r| r.key), Some("brief"));
        assert_eq!(walked(first(), "up").map(|r| r.key), Some("brief"));
        assert_eq!(walked(first(), "end").map(|r| r.key), Some("own"));
        assert!(walked(first(), "a").is_none());
    }
}
