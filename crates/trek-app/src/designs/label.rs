//! What can be done with the picked frame, at its label: words where there's room for them, then
//! icons, then only the menu that has it all.
//!
//! The label's own words are painted with the board (`draw`). Both ask `line` how the line over
//! the frame is shared out, so they never meet.

use super::moment::Do;
use super::{Area, DesignsView, MenuOf, draw};
use crate::assets::Lucide;
use crate::composer::look;
use crate::fluent;
use crate::scale::{height, radius, space, text, to_rems};
use crate::ui::Tip as _;
use gpui_kit::accesskit::Role;
use gpui_kit::component::{ActiveTheme as _, Icon, h_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use trek_core::designs::Frame;
use trek_i18n::t;

/// The bar they're in: from its edge to them with its line, and how high it is over the frame.
const EDGE: f32 = 4.;
pub(super) const BAR: f32 = height::SMALL + 2. * EDGE;
const OVER: f32 = 8.;
/// From the pane's edges.
const CLEAR: f32 = 12.;
pub(super) const ICON: f32 = 13.;
const APART: f32 = 2.;
/// The line between two groups, with the room beside it.
const RULE: f32 = 13.;
/// Between the label's words and the first action.
const AFTER: f32 = 16.;
pub(super) const MENU: f32 = 216.;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Fold {
    Words,
    Icons,
    /// Only `…`.
    Menu,
}

/// How the line over a picked frame is shared out, in the window's points.
#[derive(Debug, Clone, Copy)]
pub(super) struct Line {
    /// The top of the bar.
    pub top: Pixels,
    /// How wide the name may be, and where the rest of the label's words must end.
    pub name: Pixels,
    pub end: Pixels,
    /// Where the actions end.
    pub right: Pixels,
    pub fold: Fold,
}

/// The rooms `line` shares out, all in points: from the label's left end to the frame's right
/// edge, to whatever is next in the row, and what each thing would take.
#[derive(Debug, Clone, Copy)]
struct Rooms {
    frame: f32,
    clear: f32,
    name: f32,
    after: f32,
    words: f32,
    icons: f32,
    /// All it offers here is icons at any width: they're worth more than what's after the name.
    bare: bool,
}

/// (the name's room, whether what's after it fits, the actions' right end, how they're folded).
fn share(r: Rooms) -> (f32, bool, f32, Fold) {
    const MENU: f32 = BAR;
    let free = r.frame - r.name - r.after;
    if free >= r.words + AFTER {
        return (r.name, true, r.frame, Fold::Words);
    }
    if free >= r.icons + AFTER {
        return (r.name, true, r.frame, Fold::Icons);
    }
    if r.bare && r.frame - r.name >= r.icons + AFTER {
        return (r.name, false, r.frame, Fold::Icons);
    }
    if free >= MENU + space::M {
        return (r.name, true, r.frame, Fold::Menu);
    }
    // The name and the menu are what stays, past the frame's edge if the next one leaves room.
    let right = (r.name + space::M + MENU)
        .max(r.frame)
        .min(r.clear.max(r.frame));
    (
        (right - MENU - space::M).min(r.name).max(0.),
        false,
        right,
        Fold::Menu,
    )
}

/// What's pressed for it: its id, its icon and its words.
pub(super) fn said(what: Do) -> (&'static str, Lucide, SharedString) {
    let (id, icon, words) = match what {
        Do::Open => ("designs-open", Lucide::Frame, t!("palette-open")),
        Do::Run => ("designs-run", Lucide::Play, t!("designs-run-again")),
        Do::Close => ("designs-close", Lucide::Frame, t!("designs-close")),
        Do::Archive => (
            "designs-archive",
            Lucide::Archive,
            t!("thread-archive-confirm"),
        ),
        Do::Five => ("designs-takes", Lucide::CopyPlus, t!("designs-five")),
        Do::Versions => ("designs-takes", Lucide::Layers2, t!("designs-its-versions")),
        Do::Improve => (
            "designs-improve",
            Lucide::WandSparkles,
            t!("designs-improve"),
        ),
        Do::Point => (
            "designs-point",
            Lucide::MousePointerClick,
            t!("designs-point"),
        ),
        Do::Build => ("designs-build", Lucide::Hammer, t!("designs-build-this")),
        Do::Thread => (
            "designs-follow",
            Lucide::MessageSquare,
            t!("designs-its-thread"),
        ),
        Do::Answer => (
            "designs-answer",
            Lucide::MessageSquare,
            t!("designs-answer"),
        ),
        Do::Stop => ("designs-stop", Lucide::Square, t!("composer-stop")),
        Do::Look => ("designs-look", Lucide::Eye, t!("designs-look")),
        Do::Later => ("designs-later", Lucide::Clock, t!("updater-later")),
        Do::Keep => ("designs-keep", Lucide::Check, t!("designs-keep")),
        Do::KeepNone => ("designs-none", Lucide::X, t!("designs-keep-none")),
        Do::GoOn => ("designs-go-on", Lucide::Play, t!("designs-go-on")),
        Do::Again => (
            "designs-again",
            Lucide::RefreshCw,
            t!("connections-try-again"),
        ),
        Do::Model => ("designs-model", Lucide::Sparkles, t!("designs-pick-model")),
        Do::SignIn => ("designs-sign-in", Lucide::KeyRound, t!("settings-sign-in")),
        Do::LetGo => ("designs-let-go", Lucide::X, t!("designs-let-go")),
        Do::Remove => ("designs-let-go", Lucide::X, t!("designs-remove-page")),
        Do::AsItIs => ("designs-as-it-is", Lucide::Eye, t!("designs-as-it-is")),
        Do::Export => ("designs-export", Lucide::Download, t!("designs-export")),
        Do::Group => ("designs-to-group", Lucide::Layers, t!("designs-to-group")),
        Do::Rest => ("designs-rest", Lucide::Check, t!("designs-do-rest")),
        Do::Enough => ("designs-let-go", Lucide::X, t!("designs-do-enough")),
        Do::Add => ("designs-add", Lucide::ImagePlus, t!("designs-do-add")),
        Do::Unseen => ("designs-unseen", Lucide::Pencil, t!("designs-do-unseen")),
    };
    (id, icon, words.into())
}

/// How wide `words` are in the label over a frame.
pub(super) fn wide(words: &SharedString, font: &Font, window: &Window) -> Pixels {
    wide_at(draw::LABEL_TEXT, words, font, window)
}

fn wide_at(letters: f32, words: &SharedString, font: &Font, window: &Window) -> Pixels {
    let size = to_rems(letters).to_pixels(window.rem_size());
    let run = TextRun {
        len: words.len(),
        font: font.clone(),
        color: Hsla::default(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    (window.text_system())
        .shape_line(words.clone(), size, &[run], None)
        .width()
}

/// An action that is only ever its icon.
fn bare(what: Do) -> bool {
    what == Do::AsItIs
}

impl DesignsView {
    /// How the line over the frame `f`, the picked one, is shared out in the pane at `bounds`.
    pub(super) fn line(
        &self,
        f: &Frame,
        bounds: Bounds<Pixels>,
        font: &Font,
        window: &Window,
        cx: &App,
    ) -> Line {
        let at = self.on_screen(Area::of(f), bounds);
        let left = at.left().max(bounds.left() + px(draw::STICK));
        // On its own in the row, it may run on past the frame, but not over the next one's name.
        let clear = (self.frames().iter())
            .filter(|_| self.open.is_none())
            .filter(|o| o.x > f.x && (o.y - f.y).abs() * self.cam.z < draw::LABEL_ROOM)
            .map(|o| self.on_screen(Area::of(o), bounds).left() - px(space::M))
            .fold(bounds.right() - px(CLEAR), Pixels::min);
        let medium = Font {
            weight: FontWeight::MEDIUM,
            ..font.clone()
        };
        let after = match self.status(f) {
            // The dot or the ring, and the word if there's room for it.
            Some(status) => draw::status_wide(&status, font, window),
            None => px(-draw::AFTER_NAME),
        };
        let groups: Vec<Vec<Do>> = (self.offers(cx).label.into_iter())
            .filter(|g| !g.is_empty())
            .collect();
        let rules = groups.len().saturating_sub(1) as f32 * (RULE + APART);
        let of = |words: bool| {
            let each = groups.iter().flatten().map(|what| {
                let said = said(*what).2;
                match words && !bare(*what) {
                    true => {
                        let said = wide_at(text::LABEL, &said, font, window).as_f32();
                        2. * space::M + ICON + space::S + said + APART
                    }
                    false => height::SMALL + APART,
                }
            });
            each.sum::<f32>() + rules + BAR
        };
        let (name, _, right, fold) = share(Rooms {
            frame: (at.right()).min(bounds.right() - px(CLEAR)).as_f32() - left.as_f32(),
            clear: (clear - left).as_f32(),
            name: wide(&f.name.clone().into(), &medium, window).as_f32(),
            after: draw::AFTER_NAME + after.as_f32(),
            words: of(true),
            icons: of(false),
            bare: !groups.is_empty() && groups.iter().flatten().all(|what| bare(*what)),
        });
        let takes = match fold {
            Fold::Words => of(true),
            Fold::Icons => of(false),
            Fold::Menu => BAR,
        };
        Line {
            top: at.top() - px(OVER + BAR),
            // A hair more than measured: what's just as wide as its room isn't cut.
            name: px(name + 1.),
            end: left + px(right - takes - space::M),
            right: left + px(right),
            fold,
        }
    }

    /// The pane as it's on screen, and the font its labels have.
    pub(super) fn pane(&self) -> Bounds<Pixels> {
        Bounds {
            origin: self.corner,
            size: size(px(self.room.0), px(self.room.1)),
        }
    }

    pub(super) fn label_font(cx: &App) -> Font {
        font(cx.theme().font_family.clone())
    }

    /// The actions at the picked frame's label.
    pub(super) fn at_label(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let f = self.one()?.clone();
        let pane = self.pane();
        let line = self.line(&f, pane, &Self::label_font(cx), window, cx);
        if line.top + px(BAR) < pane.top() || line.top > pane.bottom() {
            return None;
        }
        let groups: Vec<Vec<Do>> = match line.fold {
            Fold::Menu => vec![],
            _ => self.offers(cx).label,
        };
        let words = line.fold == Fold::Words;
        let theme = cx.theme();
        let rule = theme.border;
        let mut row = h_flex().gap(px(APART));
        let mut first = true;
        for group in groups.into_iter().filter(|g| !g.is_empty()) {
            if !std::mem::replace(&mut first, false) {
                row = row.child(
                    div()
                        .flex_none()
                        .w(px(RULE))
                        .flex()
                        .justify_center()
                        .child(div().w(px(1.)).h(px(12.)).bg(rule)),
                );
            }
            for what in group {
                row = row.child(self.action(what, words && !bare(what), cx));
            }
        }
        let open = self.menu.is_some_and(|(of, _)| of == MenuOf::Frame);
        let more = self
            .small("designs-more", &t!("designs-more"), cx)
            .test_support()
            .aria_label(t!("designs-more-of", screen = &f.name))
            .w(px(height::SMALL))
            .justify_center()
            .when(open, |el| el.bg(look::pressed(cx)))
            .tip(format!("{}  .", t!("designs-more")))
            .child(
                Icon::new(Lucide::Ellipsis)
                    .size(px(14.))
                    .text_color(cx.theme().muted_foreground),
            )
            .on_click(cx.listener(|this, _, window, cx| {
                this.focus.focus(window, cx);
                this.toggle_menu(MenuOf::Frame, cx)
            }));
        Some(
            self.floating(cx)
                .id("designs-at-label")
                .role(Role::Toolbar)
                .aria_label(f.name.clone())
                .absolute()
                .top(line.top - pane.top())
                .right(pane.right() - line.right)
                .h(px(BAR))
                .p(px(EDGE - 1.)) // scale: ok, with its line it's 4
                .child(row.child(more))
                .into_any_element(),
        )
    }

    /// The shape of a small quiet control that floats over the board.
    pub(super) fn small(&self, id: &'static str, says: &str, cx: &Context<Self>) -> Stateful<Div> {
        h_flex()
            .id(id)
            .role(Role::Button)
            .aria_label(says.to_string())
            .flex_none()
            .h(px(height::SMALL))
            .rounded(px(fluent::control(radius::BUTTON)))
            .text_size(to_rems(text::LABEL))
            .cursor_pointer()
            // The wheel goes on to the board: a pan doesn't stop over a word.
            .block_mouse_except_scroll()
            .hover(|s| s.bg(look::chip_fill(cx)))
            .active(|s| s.bg(look::pressed(cx)))
    }

    fn action(&self, what: Do, words: bool, cx: &mut Context<Self>) -> AnyElement {
        let (id, icon, says) = said(what);
        let theme = cx.theme();
        let (muted, ink) = (theme.muted_foreground, theme.foreground);
        let on = match what {
            Do::Point => self.pointing.is_some(),
            Do::AsItIs => self.choosing.as_ref().is_some_and(|c| c.holding),
            Do::Build => self.building.is_some(),
            _ => false,
        };
        let key = crate::keys::shared(what.key());
        let el = self
            .small(id, &says, cx)
            .test_support()
            .when(on, |el| el.bg(look::pressed(cx)))
            .text_color(ink)
            .child(Icon::new(icon).size(px(ICON)).text_color(muted));
        let el = match words {
            true => el
                .px(px(space::M))
                .gap(px(space::S))
                .child(says.clone())
                .tip(format!("{says}  {key}")),
            false if what == Do::AsItIs => (el.w(px(height::SMALL)).justify_center())
                .tip(format!("{}  {key}", t!("designs-held", action = &*says))),
            false => (el.w(px(height::SMALL)).justify_center()).tip(format!("{says}  {key}")),
        };
        if what == Do::AsItIs {
            // Held as its key is; a press that has no way to hold turns it on, and off again.
            return el
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, window, cx| {
                        this.focus.focus(window, cx);
                        this.hold(true, cx)
                    }),
                )
                .on_mouse_up(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| this.hold(false, cx)),
                )
                .on_mouse_up_out(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| this.hold(false, cx)),
                )
                .on_click(cx.listener(|this, ev: &ClickEvent, window, cx| {
                    if matches!(ev, ClickEvent::Keyboard(_)) {
                        this.does(Do::AsItIs, window, cx)
                    }
                }))
                .into_any_element();
        }
        el.on_click(cx.listener(move |this, _, window, cx| {
            this.focus.focus(window, cx);
            this.does(what, window, cx)
        }))
        .into_any_element()
    }

    /// Where the menu of the picked frame stands in the pane: under its `…`, or where there's
    /// room beside that.
    pub(super) fn menu_at(&self, tall: f32, window: &Window, cx: &App) -> Point<Pixels> {
        let pane = self.pane();
        let Some(f) = self.one() else {
            return point(px(space::M), px(space::M));
        };
        let line = self.line(f, pane, &Self::label_font(cx), window, cx);
        let most = |room: f32, takes: f32| px((room - takes - space::M).max(space::M));
        point(
            (line.right - px(MENU) - pane.left())
                .min(most(self.room.0, MENU))
                .max(px(space::M)),
            (line.top + px(BAR + space::XS) - pane.top())
                .min(most(self.room.1, tall))
                .max(px(space::M)),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{Fold, Rooms, share};

    const ROOMS: Rooms = Rooms {
        frame: 950.,
        clear: 1100.,
        name: 36.,
        after: 100.,
        words: 470.,
        icons: 143.,
        bare: false,
    };

    #[test]
    fn words_become_icons_and_then_only_the_menu() {
        let of = |frame| share(Rooms { frame, ..ROOMS });
        assert_eq!(of(950.), (36., true, 950., Fold::Words));
        assert_eq!(of(500.), (36., true, 500., Fold::Icons));
        assert_eq!(of(250.), (36., true, 250., Fold::Menu));
        // A phone far out: its size goes, its name and the menu stay.
        assert_eq!(of(125.), (36., false, 125., Fold::Menu));
    }

    #[test]
    fn choosing_the_eye_stays_and_the_size_goes() {
        let of = |frame| {
            share(Rooms {
                frame,
                name: 62.,
                icons: 50.,
                bare: true,
                ..ROOMS
            })
        };
        assert_eq!(of(235.), (62., true, 235., Fold::Icons));
        assert_eq!(of(161.), (62., false, 161., Fold::Icons));
        assert_eq!(of(110.), (62., false, 110., Fold::Menu));
    }

    #[test]
    fn a_long_name_runs_on_to_the_next_frame_and_is_cut_there() {
        let long = Rooms {
            frame: 125.,
            name: 300.,
            ..ROOMS
        };
        assert_eq!(share(long), (300., false, 340., Fold::Menu));
        let (name, _, right, _) = share(Rooms {
            clear: 160.,
            ..long
        });
        assert_eq!((name, right), (120., 160.));
        // The next one is nearer than its own edge: it never ends before that.
        let (name, _, right, _) = share(Rooms { clear: 60., ..long });
        assert_eq!((name, right), (85., 125.));
    }

    #[test]
    fn the_words_and_the_actions_never_meet() {
        for frame in (30..1200).step_by(7) {
            for name in [10., 90., 400.] {
                for clear in [40., 200., 1300.] {
                    let frame = frame as f32;
                    let r = Rooms {
                        frame,
                        clear,
                        name,
                        ..ROOMS
                    };
                    let (name, size, right, fold) = share(r);
                    let takes = match fold {
                        Fold::Words => r.words,
                        Fold::Icons => r.icons,
                        Fold::Menu => super::BAR,
                    };
                    let says = name + if size { r.after } else { 0. };
                    assert!(
                        says + takes <= right.max(super::BAR) + 0.01,
                        "{r:?}: {name} {right}"
                    );
                    assert!(right <= frame.max(clear) + 0.01, "{r:?}: {right}");
                }
            }
        }
    }
}
