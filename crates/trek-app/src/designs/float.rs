//! What floats at the board's top: the list of its pages, folded to its name where there's little
//! room, and the tools.
//!
//! The list is a view of its own, drawn again only when what it says changes: the board is drawn
//! for each frame of a pan, and a list of a hundred rows isn't to be laid out for that.

use super::chrome::Act;
use super::work::Status;
use super::{Asking, DesignsView, MenuOf};
use crate::assets::Lucide;
use crate::composer::look;
use crate::fluent;
use crate::scale::{height, radius, space, text, to_rems};
use crate::ui::{KeyboardReachable as _, Tip as _};
use gpui_kit::accesskit::Role;
use gpui_kit::component::input::{Enter, Escape, Input, MoveDown, MoveUp};
use gpui_kit::component::{
    ActiveTheme as _, Icon, IconName, Sizable as _, StyledExt as _, h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::collections::HashSet;
use trek_core::designs;
use trek_i18n::t;

/// From the pane's edge to the list, and from its top to the list and the tools.
const EDGE: f32 = 12.;
pub(super) const TOP: f32 = 10.;
const WIDE: f32 = 224.;
/// The tools' height, and that of the list folded to its name.
pub(super) const TALL: f32 = 36.;
/// Where the view begins beside the one and under the other.
pub(super) const BESIDE_PAGES: f32 = EDGE + WIDE;
pub(super) const UNDER_TOOLS: f32 = TOP + TALL;
/// A pane narrower than this has the list folded, until it's asked for.
const ROOMY: f32 = 860.;
/// A row of the list, and the room over a group's.
const ROW: f32 = 26.;
const HEAD: f32 = 28.;
const OVER_GROUP: f32 = 4.;
/// How far in the pages of a group are: under its name, not its arrow.
const IN: f32 = 25.;

/// How the list is, for as long as Trek runs.
#[derive(Default)]
pub(super) struct List {
    /// Out or folded because somebody said so; else as there's room.
    out: Option<bool>,
    /// The groups that are folded.
    folded: HashSet<String>,
    /// The group the keyboard is at in it; else it's at the page that's picked.
    pub at: Option<String>,
}

impl List {
    /// Its groups are another board's.
    pub fn other_board(&mut self) {
        self.folded.clear();
        self.at = None;
    }
}

/// How a page stands, as a mark at the end of its row.
#[derive(Clone, Copy, PartialEq)]
enum Mark {
    Works,
    New,
    Waits,
    Left,
}

#[derive(Clone, PartialEq)]
enum Row {
    Group {
        name: SharedString,
        open: bool,
        pages: usize,
        at: bool,
        /// Not while words are written to find a page by.
        folds: bool,
    },
    Page {
        id: SharedString,
        name: SharedString,
        inside: bool,
        picked: bool,
        /// It's where the keyboard is.
        at: bool,
        mark: Option<(Mark, SharedString)>,
    },
}

/// All that the list says: it's drawn again when this isn't what it said last.
#[derive(Clone, PartialEq, Default)]
pub(super) struct Seen {
    count: usize,
    rows: Vec<Row>,
    finding: bool,
    /// Words were written that no page is called by.
    none: bool,
    adding: bool,
}

impl Seen {
    fn tall(&self) -> f32 {
        let over = (self.rows.iter().skip(1))
            .filter(|r| matches!(r, Row::Group { .. }))
            .count() as f32
            * OVER_GROUP;
        let none = if self.none { ROW } else { 0. };
        HEAD + self.rows.len() as f32 * ROW + over + none + space::XS + space::S + 2.
    }
}

pub(super) struct Pages {
    designs: WeakEntity<DesignsView>,
    input: Entity<gpui_kit::component::input::InputState>,
    focus: FocusHandle,
    scroll: ScrollHandle,
    pub seen: Seen,
}

impl DesignsView {
    /// The list and the tools are there: not over one page that's open or its versions.
    pub(super) fn has_floats(&self) -> bool {
        self.open.is_none() && self.choosing.is_none() && self.trouble.is_none()
    }

    fn lists_pages(&self) -> bool {
        self.has_floats() && !self.is_blank()
    }

    /// The list of pages is out, beside what's looked at.
    pub(super) fn pages_out(&self) -> bool {
        let roomy = self.room.0 >= ROOMY && !self.chat_open;
        self.lists_pages() && self.list.out.unwrap_or(roomy)
    }

    /// Unfold the list of pages, or fold it to its name.
    pub(super) fn put_pages(&mut self, out: bool, cx: &mut Context<Self>) {
        self.list.out = Some(out);
        self.follow(cx);
        cx.notify();
    }

    /// `L`: the keyboard goes to the list.
    pub(super) fn to_pages(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.lists_pages() {
            return;
        }
        if !self.pages_out() {
            self.put_pages(true, cx);
        }
        self.list.at = None;
        if self.at().is_none() {
            self.pick_first(cx);
        }
        let focus = self.pages.read(cx).focus.clone();
        focus.focus(window, cx);
        cx.notify();
    }

    /// Words are written to find a page by: every group is unfolded for them.
    fn has_words(&self, cx: &App) -> bool {
        self.asking == Some(Asking::Find) && !self.input.read(cx).value().trim().is_empty()
    }

    /// The group the keyboard is at in the list: gone to, or folded over the page that's picked.
    fn list_at(&self, cx: &App) -> Option<String> {
        self.list.at.clone().or_else(|| {
            let group = self.at()?.group.clone()?;
            (self.list.folded.contains(&group) && !self.has_words(cx)).then_some(group)
        })
    }

    /// The pages of the board, as the list has them now.
    fn rows(&self, cx: &App) -> Seen {
        let finding = self.asking == Some(Asking::Find);
        let (words, at) = (self.has_words(cx), self.list_at(cx));
        let found: Option<HashSet<String>> = words.then(|| self.found(cx).into_iter().collect());
        let picked: HashSet<&str> = self.picked.iter().map(String::as_str).collect();
        let last = self.picked.last().map(String::as_str);
        let mut rows = vec![];
        for group in designs::groups(self.frames()) {
            let there = |id: &&String| found.as_ref().is_none_or(|f| f.contains(*id));
            let pages: Vec<&String> = group.frames.iter().filter(there).collect();
            if pages.is_empty() {
                continue;
            }
            if let Some(name) = &group.name {
                let open = found.is_some() || !self.list.folded.contains(name);
                rows.push(Row::Group {
                    name: name.clone().into(),
                    open,
                    pages: group.frames.len(),
                    at: at.as_ref() == Some(name),
                    folds: !words,
                });
                if !open {
                    continue;
                }
            }
            for f in pages.into_iter().filter_map(|id| self.frame(id)) {
                rows.push(Row::Page {
                    id: f.id.clone().into(),
                    name: f.name.clone().into(),
                    inside: group.name.is_some(),
                    picked: picked.contains(f.id.as_str()),
                    at: at.is_none() && last == Some(&f.id),
                    mark: self.status(f).and_then(|s| Some((mark(&s)?, s.words()))),
                });
            }
        }
        Seen {
            count: self.frames().len(),
            none: words && rows.is_empty(),
            rows,
            finding,
            adding: self.menu.is_some_and(|(of, _)| of == MenuOf::New),
        }
    }

    /// The list of pages, or its name where it's folded.
    pub(super) fn page_list(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.lists_pages() || self.room.0 <= 0. {
            return None;
        }
        let place = div().absolute().left(px(EDGE)).top(px(TOP));
        if !self.pages_out() {
            let muted = cx.theme().muted_foreground;
            let chip = self
                .floating(cx)
                .id("designs-pages-folded")
                .role(Role::Button)
                .aria_label(t!("designs-pages-show"))
                .aria_expanded(false)
                .keyboard_reachable(cx)
                .test_support()
                .flex()
                .items_center()
                .h(px(TALL))
                .px(px(space::L))
                .gap(px(space::S))
                .cursor_pointer()
                .text_size(to_rems(text::LABEL))
                .child(div().font_medium().child(t!("designs-pages")))
                .child(
                    div()
                        .text_color(muted)
                        .child(self.frames().len().to_string()),
                )
                .child(
                    Icon::new(IconName::ChevronDown)
                        .size(px(12.))
                        .text_color(muted),
                )
                .tip(t!("designs-pages-show"))
                // The chip goes, and the keyboard with it to what it was pressed for.
                .on_click(cx.listener(|this, ev, window, cx| {
                    this.put_pages(true, cx);
                    match ev {
                        ClickEvent::Keyboard(_) => this.to_pages(window, cx),
                        _ => this.focus.focus(window, cx),
                    }
                }));
            return Some(place.child(chip).into_any_element());
        }
        let seen = self.rows(cx);
        let tall = seen.tall().min(self.room.1 - TOP - EDGE);
        if self.pages.read(cx).seen != seen {
            self.pages.update(cx, |pages, cx| {
                let at = |s: &Seen| {
                    let at = |r: &Row| {
                        matches!(r, Row::Page { at: true, .. } | Row::Group { at: true, .. })
                    };
                    s.rows.iter().position(at)
                };
                let now = at(&seen);
                if let Some(n) = now.filter(|_| now != at(&pages.seen)) {
                    pages.scroll.scroll_to_item(n);
                }
                pages.seen = seen;
                cx.notify();
            });
        }
        // Within its line.
        let size = StyleRefinement::default().w(px(WIDE - 2.)).h(px(tall - 2.));
        Some(
            place
                .child(
                    self.floating(cx)
                        .id("designs-pages")
                        .test_support()
                        .w(px(WIDE))
                        .h(px(tall))
                        .child(self.pages.clone().cached(size)),
                )
                .into_any_element(),
        )
    }

    /// The tools, in the middle of what the list leaves.
    pub(super) fn tools(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        /// About as wide as they are, and as the list folded to its name.
        const TOOLS: f32 = 222.;
        const FOLDED: f32 = 118.;
        if !self.has_floats() || self.room.0 <= 0. {
            return None;
        }
        let after = match self.lists_pages() {
            true if self.pages_out() => BESIDE_PAGES + space::M,
            true => EDGE + FOLDED + space::M,
            false => EDGE,
        };
        let left = (self.middle().0 - TOOLS / 2.).max(after);
        let (hand, nothing) = (self.hand || self.held_hand, self.undo.is_empty());
        let rule = || {
            div()
                .flex_none()
                .w(px(1.))
                .h(px(16.))
                .mx(px(5.)) // scale: ok, with the gaps it's as far as between two groups
                .bg(cx.theme().border)
        };
        let (rule_1, rule_2) = (rule(), rule());
        // keys: localized where used
        let tools = h_flex()
            .h(px(TALL - 2.))
            .px(px(3.)) // scale: ok, with the line it's 4
            .gap(px(space::HAIR))
            .child(self.tool(
                (
                    "designs-select",
                    Lucide::MousePointer2,
                    t!("designs-select"),
                ),
                "V",
                Some(!hand),
                |this, _, cx| this.take_hand(false, cx),
                cx,
            ))
            .child(self.tool(
                ("designs-hand", Lucide::Hand, t!("designs-hand")),
                "H",
                Some(hand),
                |this, _, cx| this.take_hand(true, cx),
                cx,
            ))
            .child(rule_1)
            .child(self.tool(
                (
                    "designs-describe",
                    Lucide::SquarePlus,
                    t!("designs-new-page"),
                ),
                "",
                None,
                |this, window, cx| this.act(Act::Describe, window, cx),
                cx,
            ))
            .child(self.tool(
                (
                    "designs-from-browser",
                    Lucide::Globe,
                    t!("designs-bring-browser"),
                ),
                "",
                None,
                |this, window, cx| this.act(Act::FromBrowser, window, cx),
                cx,
            ))
            .child(self.tool(
                (
                    "designs-pick-files",
                    Lucide::Image,
                    t!("designs-bring-files"),
                ),
                "",
                None,
                |this, window, cx| this.act(Act::PickFiles, window, cx),
                cx,
            ))
            .child(rule_2)
            .child(
                self.tool(
                    ("designs-undo", Lucide::Undo2, t!("designs-undo")),
                    "⌘Z", // keys::shared in `tool`
                    None,
                    |this, _, cx| this.undo(true, cx),
                    cx,
                )
                .when(nothing, |el| el.opacity(0.4)),
            );
        // keys: end
        Some(
            div()
                .absolute()
                .left(px(left))
                .top(px(TOP))
                .child(
                    self.floating(cx)
                        .id("designs-tools")
                        .test_support()
                        .role(Role::Toolbar)
                        .aria_label(t!("designs-tools"))
                        .child(tools),
                )
                .into_any_element(),
        )
    }

    /// One of the tools: `on` for those of which one is always taken.
    fn tool(
        &self,
        (id, icon, says): (&'static str, Lucide, String),
        key: &'static str,
        on: Option<bool>,
        act: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> gpui_kit::base::ObservedElement<Stateful<Div>> {
        let theme = cx.theme();
        let taken = on == Some(true);
        let ink = match taken {
            true => theme.background,
            false => theme.foreground.opacity(0.8),
        };
        let (fill, over) = (theme.foreground, look::chip_fill(cx));
        let tip = match key {
            "" => says.clone(),
            key => format!("{says}  {}", crate::keys::shared(key)),
        };
        div()
            .id(id)
            .role(Role::Button)
            .aria_label(says)
            .when_some(on, |el, on| el.aria_toggled(on.into()))
            .when(!key.is_empty(), |el| {
                el.aria_keyshortcuts(crate::keys::shared(key))
            })
            .keyboard_reachable(cx)
            .test_support()
            .flex_none()
            .size(px(height::REGULAR))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(fluent::control(radius::BUTTON)))
            .cursor_pointer()
            .map(|el| match taken {
                true => el.bg(fill),
                false => el.hover(move |s| s.bg(over)),
            })
            .child(Icon::new(icon).size(px(15.)).text_color(ink))
            .tip(tip)
            .on_click(cx.listener(move |this, _, window, cx| {
                act(this, window, cx);
                cx.notify();
            }))
    }

    /// The hand moves the view, wherever it's put down; the arrow picks.
    pub(super) fn take_hand(&mut self, hand: bool, cx: &mut Context<Self>) {
        self.held_hand = false;
        if std::mem::replace(&mut self.hand, hand) != hand {
            let words = if hand {
                t!("designs-hand")
            } else {
                t!("designs-select")
            };
            self.say(words, cx);
        }
    }

    /// The pointer moves the view now, whatever is under it.
    pub(super) fn has_hand(&self) -> bool {
        self.held_hand || (self.hand && self.has_floats())
    }

    /// Something is over the board that the arrows, Return and Esc are for.
    fn has_keys_over(&self) -> bool {
        let asks = self.menu.is_some() || self.building.is_some() || self.pointing.is_some();
        self.sheet || asks || !self.lists_pages()
    }

    /// A key while the list, with the focus `list`, has the keyboard: what isn't the list's is
    /// the board's. False: neither's.
    fn key_in_list(
        &mut self,
        ev: &KeyDownEvent,
        list: &FocusHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.has_keys_over() {
            self.focus.focus(window, cx);
            return self.key(ev, window, cx);
        }
        if self.list_key(&ev.keystroke, window, cx) {
            return true;
        }
        // At a group, what's picked isn't where the keyboard is.
        if self.list_at(cx).is_some() && !is_for_the_board(&ev.keystroke) {
            return false;
        }
        let used = self.key(ev, window, cx);
        if used && self.has_keys_over() && list.is_focused(window) {
            self.focus.focus(window, cx);
        }
        used
    }

    /// A key the list has for itself. False: not the list's.
    fn list_key(&mut self, k: &Keystroke, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if k.modifiers.modified() {
            return false;
        }
        let rows = self.rows(cx).rows;
        let here = |r: &Row| matches!(r, Row::Page { at: true, .. } | Row::Group { at: true, .. });
        let at = rows.iter().position(here);
        let group = self.list_at(cx);
        match k.key.as_str() {
            "down" | "up" => {
                let to = match (at, k.key == "down") {
                    (None, _) => 0,
                    (Some(n), true) => n + 1,
                    (Some(n), false) => n.saturating_sub(1),
                };
                match rows.get(to) {
                    Some(Row::Group {
                        name, pages, open, ..
                    }) => {
                        self.list.at = Some(name.to_string());
                        let says = match open {
                            true => t!("designs-group-open", group = name.as_ref(), count = *pages),
                            false => {
                                t!(
                                    "designs-group-folded",
                                    group = name.as_ref(),
                                    count = *pages
                                )
                            }
                        };
                        self.say(says, cx);
                    }
                    Some(Row::Page { id, .. }) => self.go_to_page(&id.to_string(), cx),
                    None => {}
                }
            }
            "left" | "right" if group.is_some() => {
                self.fold_group(&group.unwrap_or_default(), k.key == "left", cx)
            }
            // From a page to its group.
            "left" => {
                self.list.at = self.at().and_then(|f| f.group.clone());
            }
            "enter" | "space" if group.is_some() => {
                let name = group.unwrap_or_default();
                let folded = self.list.folded.contains(&name);
                self.fold_group(&name, !folded, cx);
            }
            "escape" if self.asking == Some(Asking::Find) => self.stop_asking(window, cx),
            "enter" | "escape" | "l" => {
                self.list.at = None;
                self.focus.focus(window, cx);
            }
            _ => return false,
        }
        cx.notify();
        true
    }

    fn fold_group(&mut self, name: &str, fold: bool, cx: &mut Context<Self>) {
        if self.has_words(cx) {
            return;
        }
        match fold {
            true => self.list.folded.insert(name.to_string()),
            false => self.list.folded.remove(name),
        };
        cx.notify();
    }

    /// The page `id` is picked, and in view.
    pub(super) fn go_to_page(&mut self, id: &str, cx: &mut Context<Self>) {
        self.list.at = None;
        if self.choosing.is_some() {
            self.leave_takes(cx);
        }
        self.leave_open(cx);
        self.pick(id.to_string(), false, cx);
        self.follow(cx);
    }
}

/// Whether `k` is for the whole board, whatever is picked.
fn is_for_the_board(k: &Keystroke) -> bool {
    let (m, key) = (k.modifiers, k.key.as_str());
    if m.secondary() && !m.alt {
        return matches!(key, "f" | "z" | "y" | "v" | "a");
    }
    let plain = !(m.platform || m.control || m.alt || m.function);
    plain
        && (matches!(k.key_char.as_deref(), Some("?" | "+"))
            || matches!(
                key,
                "?" | "+" | "=" | "-" | "0" | "1" | "n" | "z" | "g" | "v" | "h"
            ))
}

/// The mark for how a page stands; one that goes on by itself later has none.
fn mark(status: &Status) -> Option<Mark> {
    match status {
        Status::Works(..) => Some(Mark::Works),
        Status::New(_) => Some(Mark::New),
        Status::Waits(..) => Some(Mark::Waits),
        Status::Left(_) => Some(Mark::Left),
        Status::Rests(_) => None,
    }
}

impl Mark {
    fn draw(self, cx: &App) -> AnyElement {
        const DOT: f32 = 6.;
        let dot = || div().flex_none().size(px(DOT)).rounded_full();
        let ember = crate::palette::needs_you(cx);
        match self {
            Mark::Works => crate::pr_card::ring_spinner(10., crate::palette::working(cx), cx),
            Mark::New => dot().bg(crate::palette::emerald(cx)).into_any_element(),
            Mark::Waits => dot().bg(ember).into_any_element(),
            Mark::Left => dot().border(px(1.5)).border_color(ember).into_any_element(), // scale: ok, a dot's line
        }
    }
}

impl Pages {
    pub fn new(
        designs: WeakEntity<DesignsView>,
        input: Entity<gpui_kit::component::input::InputState>,
        cx: &mut Context<Self>,
    ) -> Pages {
        Pages {
            designs,
            input,
            focus: cx.focus_handle(),
            scroll: ScrollHandle::new(),
            seen: Seen::default(),
        }
    }

    /// What's pressed here is the board's to do.
    fn tell(&self, cx: &mut App, f: impl FnOnce(&mut DesignsView, &mut Context<DesignsView>)) {
        let _ = self.designs.update(cx, f);
    }

    /// A small button in the list's head.
    fn button(
        &self,
        id: &'static str,
        icon: IconName,
        says: String,
        on: bool,
        cx: &mut Context<Self>,
        act: impl Fn(&mut DesignsView, &mut Window, &mut Context<DesignsView>) + 'static,
    ) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        let over = look::chip_fill(cx);
        div()
            .id(id)
            .role(Role::Button)
            .aria_label(says.clone())
            .keyboard_reachable(cx)
            .test_support()
            .flex_none()
            .size(px(height::SMALL))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(fluent::control(radius::BUTTON)))
            .cursor_pointer()
            .when(on, |el| el.bg(look::pressed(cx)))
            .hover(move |s| s.bg(over))
            .child(Icon::new(icon).size(px(14.)).text_color(muted))
            .tip(says)
            .on_click(
                cx.listener(move |this, _, window, cx| this.tell(cx, |d, cx| act(d, window, cx))),
            )
            .into_any_element()
    }

    fn head(&self, cx: &mut Context<Self>) -> AnyElement {
        let row = h_flex()
            .flex_none()
            .h(px(HEAD))
            .pl(px(space::M))
            .gap(px(space::HAIR));
        if self.seen.finding {
            return row
                .id("designs-asks")
                .test_support()
                .capture_action(cx.listener(|this, _: &Escape, window, cx| {
                    cx.stop_propagation();
                    this.tell(cx, |d, cx| d.stop_asking(window, cx));
                }))
                .capture_action(cx.listener(|this, _: &Enter, window, cx| {
                    cx.stop_propagation();
                    this.tell(cx, |d, cx| d.answered(window, cx));
                }))
                .capture_action(cx.listener(|this, _: &MoveDown, _, cx| {
                    cx.stop_propagation();
                    this.tell(cx, |d, cx| d.find_on(false, cx));
                }))
                .capture_action(cx.listener(|this, _: &MoveUp, _, cx| {
                    cx.stop_propagation();
                    this.tell(cx, |d, cx| d.find_on(true, cx));
                }))
                .child(
                    Icon::new(IconName::Search)
                        .size(px(14.))
                        .text_color(cx.theme().muted_foreground),
                )
                .child(
                    Input::new(&self.input)
                        .appearance(false)
                        .small()
                        .flex_1()
                        .text_size(to_rems(text::LABEL)),
                )
                .into_any_element();
        }
        let muted = cx.theme().muted_foreground;
        let find = crate::keys::shared("⌘F");
        row.child(
            h_flex()
                .id("designs-pages-fold")
                .role(Role::Button)
                .aria_label(t!("designs-pages-fold"))
                .aria_expanded(true)
                .keyboard_reachable(cx)
                .test_support()
                .h(px(height::SMALL))
                .ml(px(-space::XS))
                .px(px(space::XS))
                .gap(px(space::S))
                .rounded(px(fluent::control(radius::BUTTON)))
                .cursor_pointer()
                .text_size(to_rems(text::LABEL))
                .child(div().font_medium().child(t!("designs-pages")))
                .child(div().text_color(muted).child(self.seen.count.to_string()))
                .tip(t!("designs-pages-fold"))
                .on_click(cx.listener(|this, _, window, cx| {
                    this.tell(cx, |d, cx| {
                        d.put_pages(false, cx);
                        d.focus.focus(window, cx);
                    })
                })),
        )
        .child(div().flex_1())
        .child(self.button(
            "designs-find",
            IconName::Search,
            format!("{}  {find}", t!("designs-find")),
            false,
            cx,
            |d, window, cx| d.ask(Asking::Find, window, cx),
        ))
        .child(self.button(
            "designs-add-page",
            IconName::Plus,
            t!("designs-new-screen"),
            self.seen.adding,
            cx,
            |d, window, cx| {
                d.focus.focus(window, cx);
                d.toggle_menu(MenuOf::New, cx)
            },
        ))
        .into_any_element()
    }

    fn row(&self, n: usize, row: &Row, reads: bool, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let (muted, ink) = (theme.muted_foreground, theme.foreground);
        let (over, on) = (look::chip_fill(cx), look::pressed(cx));
        let shape = |id: ElementId| {
            h_flex()
                .id(id)
                .test_support()
                .relative()
                .flex_none()
                .h(px(ROW))
                .w_full()
                .pr(px(space::M))
                .gap(px(space::S))
                .rounded(px(fluent::control(radius::BUTTON)))
                .text_size(to_rems(text::LABEL))
                .cursor_pointer()
        };
        let all = self.seen.rows.len();
        match row {
            Row::Group {
                name,
                open,
                pages,
                at,
                folds,
            } => {
                let (group, fold) = (name.to_string(), *open);
                let arrow = match open {
                    true => IconName::ChevronDown,
                    false => IconName::ChevronRight,
                };
                shape(("designs-group", n).into())
                    .role(Role::ListBoxOption)
                    .aria_label(t!(
                        "designs-group-spoken",
                        group = name.as_ref(),
                        count = *pages
                    ))
                    .aria_expanded(*open)
                    .aria_position_in_set(n + 1)
                    .aria_size_of_set(all)
                    .when(*at && reads, |el| el.aria_active_descendant())
                    .when(n > 0, |el| el.mt(px(OVER_GROUP)))
                    .pl(px(space::S))
                    .when(*at, |el| el.bg(on))
                    .hover(move |s| s.bg(over))
                    .child(match folds {
                        true => {
                            (Icon::new(arrow).size(px(12.)).text_color(muted)).into_any_element()
                        }
                        false => div().size(px(12.)).into_any_element(),
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .font_medium()
                            .text_color(ink)
                            .child(name.clone()),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.tell(cx, |d, cx| d.fold_group(&group, fold, cx))
                    }))
                    .into_any_element()
            }
            Row::Page {
                id,
                name,
                inside,
                picked,
                at,
                mark,
            } => {
                let page = id.to_string();
                let stands = mark.as_ref().map(|(_, words)| words.clone());
                let says = match &stands {
                    Some(stands) => format!("{name}, {stands}"),
                    None => name.to_string(),
                };
                shape(ElementId::Name(format!("designs-page-{id}").into()))
                    .role(Role::ListBoxOption)
                    .aria_label(says)
                    .aria_selected(*picked)
                    .aria_position_in_set(n + 1)
                    .aria_size_of_set(all)
                    .when(*at && reads, |el| el.aria_active_descendant())
                    .pl(px(if *inside { IN } else { space::M }))
                    .text_color(if *picked { ink } else { muted })
                    .map(|el| match picked {
                        true => el.bg(on),
                        false => el.hover(move |s| s.bg(over).text_color(ink)),
                    })
                    .child(div().flex_1().min_w_0().truncate().child(name.clone()))
                    .children(mark.as_ref().map(|(mark, _)| mark.draw(cx)))
                    .when_some(stands, |el, stands| el.tip(stands))
                    .on_click(cx.listener(move |this, ev: &ClickEvent, window, cx| {
                        let (page, twice) = (page.clone(), ev.click_count() == 2);
                        let m = ev.modifiers();
                        this.tell(cx, |d, cx| {
                            d.done_asking(window, cx);
                            d.focus.focus(window, cx);
                            if m.shift || m.secondary() {
                                return d.pick(page, true, cx);
                            }
                            d.go_to_page(&page, cx);
                            if twice {
                                d.open_frame(cx);
                            }
                        })
                    }))
                    .into_any_element()
            }
        }
    }
}

impl Render for Pages {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        #[cfg(any(test, feature = "test-support", feature = "shots"))]
        crate::test_support::rendered("DesignPages");
        let reads = self.focus.is_focused(window);
        let rows: Vec<AnyElement> = (self.seen.rows.iter().enumerate())
            .map(|(n, row)| self.row(n, row, reads, cx))
            .collect();
        let muted = cx.theme().muted_foreground;
        let ring = crate::ui::focus_ring(cx);
        v_flex()
            .size_full()
            .px(px(3.)) // scale: ok, with the line it's 4
            .pt(px(3.)) // scale: ok, the same
            .child(self.head(cx))
            .child(
                v_flex()
                    .id("designs-page-list")
                    .test_support()
                    .role(Role::ListBox)
                    .aria_label(t!("designs-pages"))
                    .track_focus(&self.focus.clone().tab_stop(true))
                    .focus_visible(move |s| s.shadow(ring.clone()))
                    .rounded(px(fluent::control(radius::BUTTON)))
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .pb(px(space::S))
                    .on_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| {
                        let list = this.focus.clone();
                        let used =
                            (this.designs).update(cx, |d, cx| d.key_in_list(ev, &list, window, cx));
                        if matches!(used, Ok(true)) {
                            cx.stop_propagation();
                        }
                    }))
                    .children(rows)
                    .when(self.seen.none, |el| {
                        el.child(
                            h_flex()
                                .h(px(ROW))
                                .px(px(space::M))
                                .text_size(to_rems(text::LABEL))
                                .text_color(muted)
                                .child(t!("designs-none-by-name")),
                        )
                    }),
            )
    }
}
