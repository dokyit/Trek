//! A page that isn't there yet, as a blank sheet. On an empty board it's what one begins with:
//! three things to ask for, and the ways to bring what there is. Once something is asked for, it
//! says what, and what its agent said it will be, until the page is drawn over it.
//!
//! What stands on it is as large as it would be on a page, within what can be read: smaller in a
//! small window, and gone where the sheet is only a mark on a board seen whole.

use super::chrome::Act;
use super::draw::LABEL_LINE;
use super::work::{is_waiting, tall};
use super::{Area, Cam, DesignsView};
use crate::assets::Lucide;
use crate::scale::{height, space, text, to_rems};
use crate::ui::{KeyboardReachable as _, Tip as _};
use gpui_kit::accesskit::Role;
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use trek_core::designs::Frame;
use trek_core::designs::work::Ask;
use trek_i18n::{Said, said, t};

/// What a board is called until something is asked for on it.
pub(super) fn unnamed() -> Said {
    said!("designs-unnamed-board")
}

/// What to ask for, just as it's sent, and what comes of it.
const STARTERS: usize = 3;

/// The nth of them, by its id.
fn starter(n: usize) -> (&'static str, String, String) {
    match n {
        0 => (
            "designs-start-web",
            t!("designs-start-web"),
            t!("designs-kind-web"),
        ),
        1 => (
            "designs-start-phone",
            t!("designs-start-phone"),
            t!("designs-kind-phone"),
        ),
        _ => (
            "designs-start-three",
            t!("designs-start-three"),
            t!("designs-start-three-kind"),
        ),
    }
}

/// A sheet this wide on screen has its words at their full size.
const FULL: f32 = 953.;
/// The smallest and the largest they get, of that.
const SIZES: (f32, f32) = (0.68, 1.2);
/// A sheet narrower than this says nothing.
const LEAST: f32 = 150.;
/// Its margins at the sides and over the first line, at full size.
const SIDES: f32 = 42.;
const TOP: f32 = 28.;
/// Where a row's kind and the two actions' words have no room any more.
const NARROW: f32 = 420.;
/// Words longer than this are set smaller: they're a brief, not a title.
const LONG: usize = 90;
/// How far small words shrink with the sheet, and no further.
const SMALL: f32 = 0.92; // scale: ok, a share, not a size

impl DesignsView {
    /// Nothing is on the board, or on its way there.
    pub(super) fn is_blank(&self) -> bool {
        let here = (self.kept.as_ref()).is_some_and(|k| k.board.frames.is_empty());
        here && self.coming.is_empty() && self.trouble.is_none()
    }

    /// Where the first page will be, and the view of it: just the one it's drawn in.
    pub(super) fn blank_area() -> Area {
        Area {
            x: 0.,
            y: 0.,
            w: 1440.,
            h: tall(1440.),
        }
    }

    /// A board that was emptied is looked at where its first page will be.
    pub(super) fn follow_blank(&mut self, cx: &mut Context<Self>) {
        let blank = self.is_blank();
        if blank && !std::mem::replace(&mut self.blank, blank) && !self.arrive {
            self.go(Cam::close(Self::blank_area(), self.room), cx);
        }
        self.blank = blank;
        if !blank {
            self.starter = None;
        }
    }

    /// Up or down through what there is to begin with; past the last is the box.
    pub(super) fn walk_starters(
        &mut self,
        down: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let last = STARTERS - 1;
        self.starter = match (self.starter, down) {
            (None, true) => Some(0),
            (None, false) => Some(last),
            (Some(n), true) if n == last => {
                self.write(window, cx);
                None
            }
            (Some(n), true) => Some(n + 1),
            (Some(n), false) => Some(n.saturating_sub(1)),
        };
        if let Some(n) = self.starter {
            self.say(starter(n).1, cx);
        }
        cx.notify();
    }

    /// The nth of them is asked for, as if it had been written.
    fn start_with(&mut self, n: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.asked_for(starter(n).1, vec![], cx) {
            self.focus.focus(window, cx);
        }
    }

    /// A key on an empty board: whether it was for what's there to begin with.
    pub(super) fn blank_key(
        &mut self,
        key: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        match (key, self.starter) {
            ("up", _) => self.walk_starters(false, window, cx),
            ("down", _) => self.walk_starters(true, window, cx),
            ("enter", Some(n)) => self.start_with(n, window, cx),
            _ => return false,
        }
        true
    }

    /// The sheets in sight: the empty board's, or one for each page that's still to come.
    pub(super) fn sheets(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        // Nothing has been laid out yet, or only what's open is there.
        if self.room.0 <= 0. || self.arrive || self.open.is_some() || self.choosing.is_some() {
            return vec![];
        }
        if self.is_blank() {
            return self.blank(cx);
        }
        let waiting: Vec<Frame> = (self.frames().iter().filter(|f| is_waiting(&f.id)))
            .cloned()
            .collect();
        waiting
            .iter()
            .filter_map(|f| self.asked_sheet(f, cx))
            .collect()
    }

    /// An area of the board in the pane.
    fn in_pane(&self, area: Area) -> Bounds<Pixels> {
        let pane = self.pane();
        let mut at = self.on_screen(area, pane);
        at.origin -= pane.origin;
        at
    }

    fn blank(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let at = self.in_pane(Self::blank_area());
        let wide = at.size.width.as_f32();
        let accent = crate::palette::working(cx);
        let line = 1.5;
        let k = (wide / FULL).clamp(SIZES.0, SIZES.1);
        let sheet = div()
            .id("designs-empty")
            .test_support()
            .role(Role::Group)
            .aria_label(t!("designs-new-page"))
            .absolute()
            .left(at.left() - px(line))
            .top(at.top() - px(line))
            .w(at.size.width + px(2. * line))
            .h(at.size.height + px(2. * line))
            .overflow_hidden()
            .rounded(px(2.)) // scale: ok, a page's corners, as they're painted
            .border(px(line))
            .border_color(accent)
            .bg(super::draw::blank_paper(cx))
            // Anywhere else on it is where one writes.
            .on_click(cx.listener(|this, _, window, cx| this.write(window, cx)))
            .when(wide >= LEAST, |el| {
                let rows = (0..STARTERS).map(|n| self.starter_row(n, wide, k, cx));
                let rows: Vec<_> = rows.collect();
                el.child(
                    self.on_sheet(wide, k)
                        .child(lead_line(t!("designs-start-lead"), k, cx))
                        .children(rows),
                )
            });
        let mid = at.top() - px(self.label_gap() + LABEL_LINE / 2.);
        let words = wide >= NARROW;
        let label = h_flex()
            .id("designs-new-page")
            .absolute()
            .left(at.left())
            .top(mid - px(height::SMALL / 2.))
            .w(at.size.width + px(super::label::PAST))
            .h(px(height::SMALL))
            .gap(px(2.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(to_rems(text::LABEL))
                    .font_medium()
                    .text_color(accent)
                    .child(t!("designs-new-page")),
            )
            .child(self.way_in(
                ("designs-from-browser", t!("designs-from-browser")),
                Icon::new(IconName::Globe),
                words,
                Act::FromBrowser,
                cx,
            ))
            .child(self.way_in(
                ("designs-pick-files", t!("designs-pictures")),
                Icon::new(Lucide::Image),
                words,
                Act::PickFiles,
                cx,
            ));
        vec![sheet.into_any_element(), label.into_any_element()]
    }

    /// A quiet way to bring what there is, at the label.
    fn way_in(
        &self,
        (id, says): (&'static str, String),
        icon: Icon,
        words: bool,
        act: Act,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        let ink = muted.blend(cx.theme().foreground.opacity(0.5));
        let icon = icon.size(px(super::label::ICON)).text_color(muted);
        self.small(id, &says, cx)
            .keyboard_reachable(cx)
            .test_support()
            .text_color(ink)
            .child(icon)
            .map(|el| match words {
                true => el.px(px(space::M)).gap(px(space::S)).child(says.clone()),
                false => el.w(px(height::SMALL)).justify_center(),
            })
            .tip(says)
            .on_click(cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();
                this.act(act.clone(), window, cx)
            }))
            .into_any_element()
    }

    /// The column that's written in on a sheet.
    fn on_sheet(&self, wide: f32, k: f32) -> Div {
        let sides = (SIDES * wide / FULL).clamp(14., SIDES * SIZES.1);
        v_flex()
            .w_full()
            .px(px(sides))
            .pt(px((TOP * k).min(sides)))
            .pb(px(space::M))
    }

    fn starter_row(&self, n: usize, wide: f32, k: f32, cx: &mut Context<Self>) -> AnyElement {
        let (id, words, kind) = starter(n);
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        let on = self.starter == Some(n);
        // Its ground, under the pointer or the keyboard, reaches past the words.
        const PAST: f32 = 10.;
        let ground = theme.foreground.opacity(0.05);
        div()
            .border_b_1()
            .border_color(theme.border)
            .child(
                h_flex()
                    .id(id)
                    .keyboard_reachable(cx)
                    .test_support()
                    .role(Role::Button)
                    .aria_label(format!("{words}. {kind}"))
                    .aria_selected(on)
                    .min_h(px(60. * k - 1.))
                    .py(px(12. * k))
                    .mx(px(-PAST))
                    .px(px(PAST))
                    .gap(px(space::M))
                    .cursor_pointer()
                    .block_mouse_except_scroll()
                    .when(on, |el| el.bg(ground))
                    .hover(|s| s.bg(ground))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .line_clamp(2)
                            .text_size(to_rems(22. * k)) // scale: ok, the sheet's words grow with it
                            .line_height(to_rems(30. * k))
                            .child(words),
                    )
                    .when(wide >= NARROW, |el| {
                        el.child(
                            div()
                                .flex_none()
                                .text_size(to_rems(text::BODY * k.max(SMALL)))
                                .text_color(muted)
                                .child(kind),
                        )
                    })
                    .child(
                        Icon::new(IconName::ChevronRight)
                            .size(px(14.))
                            .text_color(muted.opacity(if on { 1. } else { 0.7 })),
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.start_with(n, window, cx)
                    })),
            )
            .into_any_element()
    }

    /// What was asked for, on the place of the page that's to come of it.
    fn asked_sheet(&self, f: &Frame, cx: &mut Context<Self>) -> Option<AnyElement> {
        let at = self.in_pane(Area::of(f));
        let (w, h) = self.room;
        let out = at.left() > px(w) || at.right() < px(0.) || at.top() > px(h);
        let wide = at.size.width.as_f32();
        if out || at.bottom() < px(0.) || wide < LEAST {
            return None;
        }
        let left = self.chat.left_on(&f.id).map(|(_, l)| l);
        let ask = (self.job_on(&f.id).map(|j| &j.ask)).or(left.map(|l| &l.ask));
        let Some(Ask::New { words, .. }) = ask else {
            return None;
        };
        let files = trek_core::designs::given::names(words).join(", ");
        let words = trek_core::designs::given::said(words);
        let plan = left.map(|l| l.plan.clone()).unwrap_or_default();
        let theme = cx.theme();
        let k = (wide / FULL).clamp(SIZES.0, SIZES.1);
        let (size, line) = match words.chars().count() > LONG {
            true => (17. * k.max(0.8), 25. * k.max(0.8)),
            false => (22. * k, 30. * k),
        };
        let column = self
            .on_sheet(wide, k)
            .child(lead_line(t!("designs-asked"), k, cx))
            .child(
                div()
                    .pt(px(space::L * k))
                    .pb(px(space::XL * k))
                    .border_b_1()
                    .border_color(theme.border)
                    .text_size(to_rems(size))
                    .line_height(to_rems(line))
                    .child(div().line_clamp(6).child(words.clone()))
                    .when(!files.is_empty(), |el| {
                        let k = k.max(SMALL);
                        el.child(
                            div()
                                .pt(px(space::S * k))
                                .text_size(to_rems(text::BODY * k))
                                .line_height(to_rems(20. * k))
                                .text_color(theme.muted_foreground)
                                .truncate()
                                .child(files.clone()),
                        )
                    }),
            )
            .when(!plan.is_empty(), |el| {
                let k = k.max(0.87); // scale: ok, a share, not a size
                el.child(
                    div()
                        .pt(px(space::XL * k))
                        .text_size(to_rems(15. * k)) // scale: ok, the sheet's words grow with it
                        .line_height(to_rems(23. * k))
                        .text_color(theme.muted_foreground)
                        .child(plan.clone()),
                )
            });
        Some(
            div()
                .id(ElementId::Name(format!("designs-asked-{}", f.id).into()))
                .role(Role::Group)
                .aria_label(match files.is_empty() {
                    true => t!(
                        "designs-asked-label",
                        name = &f.name,
                        words = words,
                        plan = plan
                    ),
                    false => t!(
                        "designs-asked-label-files",
                        name = &f.name,
                        words = words,
                        files = files,
                        plan = plan
                    ),
                })
                .absolute()
                .left(at.left())
                .top(at.top())
                .w(at.size.width)
                .h(at.size.height)
                .overflow_hidden()
                .child(column)
                .into_any_element(),
        )
    }

    /// Whether what's to be done about what isn't done is `what`, for tests and pictures.
    #[cfg(any(test, feature = "test-support", feature = "shots"))]
    pub fn left_offers(&self, cx: &App) -> Vec<String> {
        use super::moment::Do;
        let under = self.under(cx);
        let ways: Vec<Do> = match under {
            Some(super::moment::Under::Left { ways, .. }) => ways,
            _ => vec![],
        };
        (ways
            .into_iter()
            .map(|way| super::label::said(way).2.to_string()))
        .collect()
    }
}

fn lead_line(words: String, k: f32, cx: &App) -> Div {
    let k = k.max(SMALL);
    div()
        .pb(px(6. * k))
        .text_size(to_rems(text::BODY * k))
        .line_height(to_rems(20. * k))
        .text_color(cx.theme().muted_foreground)
        .child(words.to_string())
}
