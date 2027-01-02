//! The message box of a board of designs (`Scope::Design`), and its slim look.
//!
//! One box, drawn in one of two places: whole, in the panel beside the board, or slim at the
//! board's foot while that's closed. The words, the caret, what's attached and what it runs with
//! are the box's own, so none of them is lost when it goes from one to the other.

use super::{Composer, look};
use crate::fluent;
use crate::scale::{radius, space, text, to_rems};
use crate::ui::{KeyboardReachable as _, Tip as _};
use gpui_kit::accesskit::Role;
use gpui_kit::component::{ActiveTheme as _, Icon, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::path::PathBuf;
use trek_i18n::t;

/// What the board says of the box.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct OnBoard {
    /// The board, by its folder: what's typed is for its thread, whatever is picked on it.
    pub board: String,
    /// What to write, as the placeholder.
    pub hint: SharedString,
    /// The part of a page that's pointed at, by name.
    pub part: Option<SharedString>,
    /// Why nothing can be sent now.
    pub cant: Option<SharedString>,
    /// It's at the board's foot, not in the panel.
    pub slim: bool,
    /// The board is empty: over the box are things to begin with, and an arrow goes there while
    /// nothing is written.
    pub starts: bool,
}

/// What the box asks of the board.
pub enum BoardEvent {
    /// The part that's pointed at isn't meant any more.
    LetGo,
    /// Esc: the board has the keyboard again. What's written stays.
    Leave,
    /// From its +: a page from the Browser, or pictures and pages from files, onto the board.
    FromBrowser,
    PickFiles,
    /// An arrow, down or up, to what an empty board begins with.
    Walk(bool),
}

impl EventEmitter<BoardEvent> for Composer {}

/// The chip of the part that's pointed at.
const CHIP: f32 = 24.;

impl Composer {
    pub(super) fn is_slim(&self) -> bool {
        self.on_board.as_ref().is_some_and(|b| b.slim)
    }

    /// The board says what the box is about now.
    pub fn set_on_board(&mut self, to: OnBoard, window: &mut Window, cx: &mut Context<Self>) {
        if self.on_board.as_ref() == Some(&to) {
            return;
        }
        let slim = to.slim;
        if !self.on_board.as_ref().is_some_and(|b| b.slim == slim) {
            let rows = if slim { 1 } else { 2 };
            self.input.update(cx, |s, cx| s.set_min_rows(rows, cx));
        }
        let hint = to.hint.to_string();
        self.on_board = Some(to);
        self.follow_route(window, cx);
        if self.placeholder != hint {
            (self.input).update(cx, |s, cx| s.set_placeholder(hint.clone(), window, cx));
            self.placeholder = hint.into();
        }
        cx.notify();
    }

    /// Record its height for the window's cache; a change draws it again, uncached.
    pub(super) fn measure_height(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let height_cell = self.height.clone();
        let end = self.steps.end.clone();
        let me = cx.entity().downgrade();
        canvas(
            move |bounds, _, cx| {
                let settled = height_cell.replace(bounds.size.height) == bounds.size.height;
                // (Placed by its last height, a frame that changes it says nothing of where it ends.)
                end.set(settled.then(|| bounds.bottom()));
                if !settled {
                    let me = me.clone();
                    cx.defer(move |cx| {
                        let _ = me.update(cx, |_, cx| cx.notify());
                    });
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
    }

    /// How tall it was when last drawn.
    pub fn drawn_height(&self) -> Pixels {
        self.height.get()
    }

    /// Up or down in an empty box over an empty board: true, and the board has it.
    pub(super) fn walks_board(&self, down: bool, cx: &mut Context<Self>) -> bool {
        let starts = self.on_board.as_ref().is_some_and(|b| b.starts && b.slim);
        let blank = self.input.read(cx).value().is_empty() && self.outbox.is_empty();
        if !starts || !blank || self.pickers.trigger.is_some() || self.pickers.model_open {
            return false;
        }
        cx.stop_propagation();
        cx.emit(BoardEvent::Walk(down));
        true
    }

    /// The choice of agent and model, open.
    pub fn open_models(&mut self, cx: &mut Context<Self>) {
        super::pickers::open_model_menu(self, cx);
    }

    /// The part that's pointed at, with a way to let go of it.
    pub(super) fn part_chip(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let part = self.on_board.as_ref()?.part.clone()?;
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        Some(
            h_flex()
                .id("composer-part")
                .test_support()
                .role(Role::Group)
                .aria_label(t!("designs-only-part", part = &*part))
                .flex_none()
                .max_w(px(240.))
                .h(px(CHIP))
                .pl(px(space::M))
                .pr(px(space::XS))
                .gap(px(space::S))
                .rounded(px(fluent::control(radius::BUTTON)))
                .bg(look::pressed(cx))
                .text_size(to_rems(text::LABEL))
                .child(
                    Icon::new(crate::assets::Lucide::MousePointerClick)
                        .size(px(12.))
                        .text_color(muted),
                )
                .child(div().min_w_0().truncate().child(part))
                .child(
                    div()
                        .id("composer-part-let-go")
                        .keyboard_reachable(cx)
                        .test_support()
                        .role(Role::Button)
                        .aria_label(t!("designs-not-only-part"))
                        .flex()
                        .flex_none()
                        .size(px(16.))
                        .items_center()
                        .justify_center()
                        .rounded(px(fluent::control(radius::CONTROL)))
                        .cursor_pointer()
                        .hover(|s| s.bg(look::chip_fill(cx)))
                        .tip(t!("designs-not-only-part"))
                        .child(
                            Icon::new(crate::assets::Lucide::X)
                                .size(px(11.))
                                .text_color(muted),
                        )
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(BoardEvent::LetGo))),
                )
                .into_any_element(),
        )
    }

    /// The slim look: one line while nothing is written, and the words over it once there are.
    pub(super) fn slim_card(
        &mut self,
        model: AnyElement,
        send: AnyElement,
        voice_row: Option<impl IntoElement>,
        measure: AnyElement,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let hearing = self.voice.active();
        let written = hearing || voice_row.is_some() || {
            let words = !self.input.read(cx).value().is_empty();
            words || !self.outbox.is_empty() || !self.quotes.is_empty()
        };
        let plus = self.plus_button(cx).into_any_element();
        let part = self.part_chip(cx);
        let words = |el: Div| el.text_size(rems(look::TEXT));
        let input = match hearing {
            true => (div().px(px(look::INPUT_INSET)))
                .child(self.voice_preview(window, cx))
                .into_any_element(),
            false => (div().relative())
                .child(self.textarea(cx))
                .children(super::pickers::slash_ghost_overlay(self, cx))
                .into_any_element(),
        };
        let strip = self.attachment_strip(cx);
        let quotes = (!self.quotes.is_empty()).then(|| self.quote_strip(cx));
        let ends = |el: Div| {
            el.child(div().min_w(px(56.)).flex_none().child(model))
                .child(div().flex_none().pl(px(space::XS)).child(send))
        };
        let row = h_flex()
            .min_w_0()
            .min_h(px(look::CONTROL))
            .gap(px(look::GAP));
        let card = v_flex()
            .relative()
            .w_full()
            .child(measure)
            .rounded(px(look::RADIUS))
            .bg(look::card_fill(cx))
            .border_1()
            .border_color(cx.theme().border)
            .shadow(crate::designs::floats(cx));
        // The line round it is outside what the notes measure.
        let pad = space::S - 1.;
        let card = if !written {
            let line = row.child(plus).children(part).child(
                words(
                    div()
                        .flex_1()
                        .min_w_0()
                        .ml(px(space::S - look::INPUT_INSET)),
                )
                .child(input),
            );
            card.p(px(pad)).child(ends(line))
        } else {
            let foot = match voice_row {
                Some(voice) => div().child(voice),
                None => {
                    let line = row.px(px(pad)).pb(px(pad)).child(plus).children(part);
                    ends(line.child(div().flex_1().min_w(px(space::XS))))
                }
            };
            card.children(strip)
                .children(quotes)
                .child(
                    words(div())
                        .px(px(space::M + pad - look::INPUT_INSET))
                        // The field has 4 of its own over its text and under it.
                        .pt(px(space::L - 1. - 4.)) // scale: ok, 12 in all, line and field counted
                        .pb(px(space::S))
                        .child(input),
                )
                .child(foot)
        };
        self.board_card(card, window, cx)
    }

    /// The box whole, in the panel beside the board: a thread's own, without what a board has no
    /// use for (a project, an access level, a plan).
    pub(super) fn whole_card(
        &mut self,
        model: AnyElement,
        mic: Option<AnyElement>,
        send: AnyElement,
        voice_row: Option<impl IntoElement>,
        measure: AnyElement,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let part = self.part_chip(cx);
        let pointed = part.is_some();
        let hearing = self.voice.active();
        let input = match hearing {
            true => self.voice_preview(window, cx).into_any_element(),
            false => (div().relative())
                .child(self.textarea(cx))
                .children(super::pickers::slash_ghost_overlay(self, cx))
                .into_any_element(),
        };
        let inset = if hearing { 0. } else { look::INPUT_INSET };
        let strip = self.attachment_strip(cx);
        let quotes = (!self.quotes.is_empty()).then(|| self.quote_strip(cx));
        let foot = match voice_row {
            Some(voice) => div().child(voice),
            None => h_flex()
                .pl(px(look::ROW_START))
                .pr(px(space::M))
                .pt(px(4.))
                .pb(px(space::M))
                .gap(px(look::GAP))
                .min_w_0()
                .child(self.plus_button(cx))
                .child(div().min_w(px(56.)).child(model))
                .child(div().flex_1().min_w(px(4.)))
                .children(mic)
                .child(send),
        };
        let card = v_flex()
            .relative()
            .w_full()
            .child(measure)
            .rounded(px(look::RADIUS))
            .bg(look::card_fill(cx))
            .border_1()
            .border_color(look::ring(cx))
            .shadow(look::card_shadow(cx))
            .children(part.map(|part| {
                (h_flex()
                    .px(px(look::PAD - space::XS))
                    .pt(px(look::PAD_Y - 2.)))
                .child(part)
            }))
            .children(strip)
            .children(quotes)
            .child(
                div()
                    .px(px(look::PAD - inset))
                    .pt(px(if pointed { space::XS } else { look::ABOVE_TEXT }))
                    .text_size(rems(look::TEXT))
                    .child(input),
            )
            .child(foot);
        self.board_card(card, window, cx)
    }

    /// The card with what floats over it, and what can be dropped on it.
    fn board_card(&mut self, card: Div, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let picker = super::pickers::picker(self, window, cx);
        let drop_tint = crate::palette::accent(cx);
        div()
            .id("composer-card")
            .test_support()
            .relative()
            .w_full()
            .child(self.measure_height(cx))
            .child(card)
            .when_some(picker, |el, picker| {
                el.child(
                    div()
                        .absolute()
                        .bottom_full()
                        .left_0()
                        .w_full()
                        .pb(px(space::M))
                        .child(picker),
                )
            })
            .drag_over::<ExternalPaths>(move |s, _, _, _| s.opacity(0.85).border_color(drop_tint))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, window, cx| {
                this.add_paths(paths.paths(), window, cx)
            }))
            .into_any_element()
    }

    /// Which agent and model, for the board to show where it asks for them too.
    pub fn model_control(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let agent = self.workspace.read(cx).prefs_in(&self.scope).agent;
        let tip = agent.display_name().into();
        super::pickers::model_pill(self, true, false, false, false, tip, window, cx)
    }

    /// What couldn't be sent after all is in the box again, before what was typed since.
    pub fn not_sent(
        &mut self,
        words: &str,
        images: &[PathBuf],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let since = self.input.read(cx).value().to_string();
        let all = match since.trim().is_empty() {
            true => words.to_string(),
            false => format!("{words}\n{since}"),
        };
        let images = [images, &self.outbox.paths].concat();
        self.put_back(&all, images, Some(all.len()), window, cx);
    }
}
