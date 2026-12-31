//! What a board begins with. An empty one shows three things to ask for, as pictures of what
//! each could be. Once something is asked for, its page is a blank sheet that says what, and what
//! its agent said it will be, until the page is drawn over it.
//!
//! What stands on a sheet is as large as it would be on a page, within what can be read: smaller in a
//! small window, and gone where the sheet is only a mark on a board seen whole.

use super::work::{is_waiting, tall};
use super::{Area, DesignsView};
use crate::scale::{radius, space, text, to_rems};
use crate::ui::KeyboardReachable as _;
use gpui_kit::accesskit::Role;
use gpui_kit::component::{ActiveTheme as _, StyledExt as _, h_flex, v_flex};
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

/// What the nth of them could be: its pictures, and how wide each is (`SHOWN` high).
fn shown(n: usize) -> (&'static [&'static str], f32, f32) {
    match n {
        0 => (&["designs/bulbs.jpg"], 440., 4.),
        1 => (&["designs/tide.jpg"], PHONE, 15.),
        _ => (
            &[
                "designs/museum-1.jpg",
                "designs/museum-2.jpg",
                "designs/museum-3.jpg",
            ],
            PHONE,
            15.,
        ),
    }
}

const SHOWN: f32 = 275.;
const PHONE: f32 = 127.;
/// Between two things to ask for, and between two phones of one.
const BETWEEN: f32 = 44.;
const PHONES: f32 = 14.;
/// All three beside each other, and what they need over and under the pictures.
const ACROSS: f32 = 1064.;
const WORDS: f32 = 190.;

/// A sheet this wide on screen has its words at their full size.
const FULL: f32 = 953.;
/// The smallest and the largest they get, of that.
const SIZES: (f32, f32) = (0.68, 1.2);
/// A sheet narrower than this says nothing.
const LEAST: f32 = 150.;
/// Its margins at the sides and over the first line, at full size.
const SIDES: f32 = 42.;
const TOP: f32 = 28.;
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
            self.go(self.close_to(Self::blank_area()), cx);
        }
        self.blank = blank;
        if !blank {
            self.starter = None;
        }
    }

    /// `up` from the box to what there is to begin with, where it was last; down is the box again.
    pub(super) fn walk_starters(
        &mut self,
        down: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match down {
            true => {
                self.starter = None;
                self.write(window, cx);
                cx.notify();
            }
            false => self.to_starter(self.starter.unwrap_or(0), cx),
        }
    }

    fn to_starter(&mut self, n: usize, cx: &mut Context<Self>) {
        self.starter = Some(n);
        let (_, words, kind) = starter(n);
        self.say(format!("{words}. {kind}"), cx);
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
            ("left" | "right", None) => self.to_starter(0, cx),
            ("left", Some(n)) => self.to_starter(n.saturating_sub(1), cx),
            ("right", Some(n)) => self.to_starter((n + 1).min(STARTERS - 1), cx),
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
        let (w, h) = self.room;
        // As large as they're drawn, or as there's room for, down to where they say nothing.
        let foot = super::chrome::FLOATS + self.floor(cx) + space::XXL;
        let tall = h - super::float::UNDER_TOOLS - foot - WORDS;
        // scale: ok, a share, not a size
        let k = ((w - 2. * space::SECTION) / ACROSS)
            .min(tall / SHOWN)
            .clamp(0.3, 1.); // scale: ok, a share, not a size
        let each: Vec<_> = (0..STARTERS).map(|n| self.starter_card(n, k, cx)).collect();
        let muted = cx.theme().muted_foreground;
        let begin = v_flex()
            .id("designs-empty")
            .test_support()
            .role(Role::Group)
            .aria_label(t!("designs-start-lead"))
            .absolute()
            .size_full()
            .pt(px(super::float::UNDER_TOOLS))
            .pb(px(foot))
            .items_center()
            .justify_center()
            // Anywhere else on it is where one writes.
            .on_click(cx.listener(|this, _, window, cx| {
                if !this.has_hand() {
                    this.write(window, cx)
                }
            }))
            .child(
                v_flex()
                    .w(px(ACROSS * k))
                    .child(
                        div()
                            .text_size(to_rems(text::DISPLAY_S))
                            .font_semibold()
                            .child(t!("designs-start-lead")),
                    )
                    .child(
                        h_flex()
                            .items_start()
                            .pt(px(44. * k)) // scale: ok, the empty board's own room, which shrinks with it
                            .gap(px(BETWEEN * k))
                            .children(each),
                    )
                    .child(
                        div()
                            .pt(px(48. * k)) // scale: ok, the same
                            .text_size(to_rems(text::BODY))
                            .text_color(muted)
                            .child(t!("designs-start-others")),
                    ),
            );
        vec![begin.into_any_element()]
    }

    /// One thing to begin with: what it could be, what's asked for, and what comes of it.
    fn starter_card(&self, n: usize, k: f32, cx: &mut Context<Self>) -> AnyElement {
        let (id, words, kind) = starter(n);
        let (pictures, wide, round) = shown(n);
        let theme = cx.theme();
        let on = self.starter == Some(n);
        let ground = theme.foreground.opacity(0.05);
        let line = theme
            .foreground
            .opacity(if theme.mode.is_dark() { 0.09 } else { 0.07 });
        let all = pictures.len() as f32;
        // Its ground, under the pointer or the keyboard, reaches past the pictures.
        const PAST: f32 = 12.;
        v_flex()
            .id(id)
            .keyboard_reachable(cx)
            .test_support()
            .role(Role::Button)
            .aria_label(format!("{words}. {kind}"))
            .aria_selected(on)
            .flex_none()
            .w(px((wide * all + PHONES * (all - 1.)) * k + 2. * PAST))
            .m(px(-PAST))
            .p(px(PAST))
            .rounded(px(radius::CARD))
            .cursor_pointer()
            .block_mouse_except_scroll()
            .when(on, |el| el.bg(ground))
            .hover(|s| s.bg(ground))
            .child(
                h_flex()
                    .gap(px(PHONES * k))
                    .children(pictures.iter().map(|picture| {
                        div()
                            .flex_none()
                            .relative()
                            .w(px(wide * k))
                            .h(px(SHOWN * k))
                            .child(
                                img(*picture).size_full().rounded(px((round * k).max(2.))), // scale: ok, as on the board
                            )
                            .child(
                                div()
                                    .absolute()
                                    .inset_0()
                                    .rounded(px((round * k).max(2.))) // scale: ok, the same
                                    .border_1()
                                    .border_color(line),
                            )
                    })),
            )
            .child(
                div()
                    .pt(px(space::L))
                    // A phone is narrower than what it's called.
                    .mr(px(-space::XXL))
                    .text_size(to_rems(text::BODY))
                    .font_medium()
                    .child(words),
            )
            .child(
                div()
                    .pt(px(space::HAIR))
                    .mr(px(-space::XXL))
                    .text_size(to_rems(text::LABEL))
                    .text_color(theme.muted_foreground)
                    .child(kind),
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();
                this.start_with(n, window, cx)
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
                .rounded(super::draw::corners(f, self.cam.z))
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
