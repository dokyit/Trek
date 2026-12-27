//! The composer's look: a near-white card with a hairline and a soft shadow, one quiet row of
//! controls that show no shape until they're used or on, an ember send, and menus that float as
//! cards of their own. Every colour comes from the theme (or `palette`), so Night follows Paper.

use crate::fluent::{self, ControlExt as _};
use crate::palette;
use crate::scale::{height, radius, space, text, to_rems};
use gpui_kit::component::{ActiveTheme as _, face, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use trek_core::Effort;

/// A toolbar control's height (chips, `+`, mic, send).
pub const CONTROL: f32 = height::REGULAR;
/// The room beside the words, in the card and in the user's bubble over it.
pub const PAD: f32 = space::XL;
/// The room over the words, in the card and in the bubble, and under them in the bubble.
pub const PAD_Y: f32 = space::L;
/// The card's corner radius.
pub const RADIUS: f32 = fluent::surface(radius::CARD);
/// Between toolbar controls: their own sides keep their words apart.
pub const GAP: f32 = space::HAIR;
/// Where a row of controls starts, so its first icon stands under the text's first letter.
pub const ROW_START: f32 = row_start(PAD);

const fn row_start(pad: f32) -> f32 {
    pad - (CONTROL - ICON) / 2.
}
/// A chip's label, in px.
pub const LABEL: f32 = text::LABEL;
/// A chip's icon, in px.
pub const ICON: f32 = 14.;
/// The glyph alone on a square of the row: Send's arrow.
pub const CONTROL_GLYPH: f32 = 16.;
/// The kit's multi-line input pads its text by this much on each side; the composer takes it
/// off its own padding, so the text lines up with the `+` under it.
pub const INPUT_INSET: f32 = 10.;
/// The room over the textarea with nothing above it in the card: the input has 4 px of its own.
pub const ABOVE_TEXT: f32 = PAD_Y - 4.;
/// Room a Trek theme's prompt mark takes before the text (`[composer] prompt`).
pub const PROMPT: f32 = 16.;

/// A Trek theme's prompt mark, in the accent, where the first line of text is: `above` is the
/// room the composer leaves over its textarea, whose own text starts a little under its top.
pub fn prompt_mark(mark: String, above: f32, cx: &App) -> AnyElement {
    div()
        .absolute()
        .left(px(PAD - 1.))
        .top(px(above + 4.5))
        .text_color(palette::accent(cx))
        .font_weight(FontWeight::SEMIBOLD)
        .child(mark)
        .into_any_element()
}

/// The prompt's text size and line height in rems: 13 px on 20 at the default 14 px UI size,
/// and they grow with it.
pub const TEXT: f32 = text::BODY / crate::scale::REM;

fn dark(cx: &App) -> bool {
    cx.theme().mode.is_dark()
}

/// A menu's row under the pointer.
pub fn chip_fill(cx: &App) -> Hsla {
    quiet(cx).hover.fill
}

/// A control that's on, or whose menu is open.
pub fn pressed(cx: &App) -> Hsla {
    quiet(cx).chosen.fill
}

fn quiet(cx: &App) -> face::Faces {
    face::quiet(cx.theme().muted_foreground, cx.theme().foreground, cx)
}

/// The card and its menus (`#FDFDFD`).
pub fn card_fill(cx: &App) -> Hsla {
    cx.theme().popover
}

/// The 1 px ring round the card and its menus (about 6 % black).
pub fn hairline(cx: &App) -> Hsla {
    cx.theme()
        .foreground
        .opacity(if dark(cx) { 0.1 } else { 0.06 })
}

/// The ring round the card or a menu itself. [`hairline`] stays as it is for the rules inside them.
pub fn ring(cx: &App) -> Hsla {
    fluent::stroke(hairline(cx), cx)
}

/// The card's soft drop shadow (0 4 16, 3.5 % black).
pub fn card_shadow(cx: &App) -> Vec<BoxShadow> {
    fluent::card_shadow(vec![BoxShadow {
        color: hsla(0., 0., 0., if dark(cx) { 0.35 } else { 0.05 }),
        offset: point(px(0.), px(4.)),
        blur_radius: px(16.),
        spread_radius: px(0.),
        inset: false,
    }])
}

/// A menu's shadow: the card's, a touch firmer, so it reads over the card it overlaps.
pub fn menu_shadow(cx: &App) -> Vec<BoxShadow> {
    let a = if dark(cx) { 0.4 } else { 0.07 };
    fluent::flyout_shadow(
        vec![
            BoxShadow {
                color: hsla(0., 0., 0., a),
                offset: point(px(0.), px(4.)),
                blur_radius: px(16.),
                spread_radius: px(0.),
                inset: false,
            },
            BoxShadow {
                color: hsla(0., 0., 0., a * 0.5),
                offset: point(px(0.), px(1.)),
                blur_radius: px(3.),
                spread_radius: px(0.),
                inset: false,
            },
        ],
        cx,
    )
}

/// The card's own ground, in a chip's shape, under what lies straight on the chat pane: a new
/// thread's chips and the line under its card, when the user's art is behind them
/// (`Workspace::draft_on_art`).
pub fn ground<E: Styled>(el: E, cx: &App) -> E {
    el.rounded_control().bg(card_fill(cx))
}

/// What [`ground_line`] takes beside its text: its padding and its ring.
pub const GROUND_LINE: f32 = 2. * space::M + 2.;

/// [`ground`] for bare text, with room round it and the card's ring.
pub fn ground_line<E: Styled + FluentBuilder>(el: E, on_art: bool, cx: &App) -> E {
    el.when(on_art, |el| {
        ground(el, cx)
            .px(px(space::M))
            .py(px(space::HAIR))
            .border_1()
            .border_color(ring(cx))
    })
}

/// A menu over the composer: the card's fill, hairline and shadow, radius 14, rows inset 4.
pub fn surface(cx: &App) -> Div {
    v_flex()
        .p(px(4.))
        .rounded(px(fluent::surface(radius::CARD)))
        .bg(card_fill(cx))
        .border_1()
        .border_color(ring(cx))
        .shadow(menu_shadow(cx))
        .text_size(px(text::BODY))
        .text_color(cx.theme().foreground)
}

/// A row in a [`surface`]: 28 px, a quiet highlight with radius 7 when hovered or `active`.
pub fn row(id: impl Into<ElementId>, active: bool, cx: &App) -> Stateful<Div> {
    use crate::ui::KeyboardReachable as _;
    let fill = chip_fill(cx);
    h_flex()
        .id(id)
        .keyboard_reachable(cx)
        .px(px(space::M))
        .min_h(px(28.))
        .gap(px(8.))
        .rounded(px(fluent::control(radius::BUTTON)))
        .text_size(px(text::BODY))
        .cursor_pointer()
        .when(active, |el| el.bg(fill))
        .hover(move |s| s.bg(fill))
}

/// Where a [`picked_row`]'s content starts: Windows' further in than a [`row`]'s, for its bar.
pub const PICKED_ROW_START: f32 = if fluent::WINDOWS { space::L } else { space::M };

/// A [`row`] that can be the one chosen. Not for a row lit because its side menu is open: that's
/// [`row`]'s `active`, and Windows' accent bar would say it was picked. Windows starts these rows
/// further in, or the bar beside an effort's signal reads as one more of its bars.
pub fn picked_row(id: impl Into<ElementId>, selected: bool, cx: &App) -> Stateful<Div> {
    row(id, selected, cx)
        .relative()
        .pl(px(PICKED_ROW_START))
        .children(fluent::selection_bar(selected, cx))
}

/// A menu row's leading icon. Windows gives it the width of [`effort_bars`], so the labels of rows
/// with either one start at the same x.
pub fn row_icon(icon: impl IntoElement) -> AnyElement {
    if fluent::WINDOWS {
        div()
            .w(px(16.))
            .flex_none()
            .flex()
            .justify_center()
            .child(icon)
            .into_any_element()
    } else {
        icon.into_any_element()
    }
}

/// A kit button (a menu's trigger) as a control of the row, drawn as `ui::Pill` is. `content`:
/// its icon and label, side by side.
pub fn chip_button(
    button: gpui_kit::component::button::Button,
    content: Vec<AnyElement>,
    cx: &App,
) -> gpui_kit::component::button::Button {
    use gpui_kit::component::Sizable as _;
    use gpui_kit::component::button::ButtonVariants as _;
    button
        .ghost()
        .small()
        .h(px(CONTROL))
        .px(px(space::M))
        .rounded(px(fluent::control(radius::CONTROL)))
        .child(
            h_flex()
                .min_w_0()
                .gap(px(space::S))
                .text_size(to_rems(LABEL))
                .text_color(cx.theme().muted_foreground)
                .children(content),
        )
}

/// A menu's trigger that shortens when its row runs out of room. The menu wraps the control in a
/// box of its own, and that box is what has to give way.
pub fn gives_way(control: impl IntoElement) -> AnyElement {
    div().min_w_0().child(control).into_any_element()
}

/// The room beside the words of a message to a bot, as its bubble has.
const BOT_PAD: f32 = space::L;

/// The box a message to a bot is written in: the composer's own fill, line and shadow.
pub fn message_box(cx: &App) -> Div {
    v_flex()
        .w_full()
        .p(px(row_start(BOT_PAD)))
        .gap(px(space::XS))
        .rounded(px(RADIUS))
        .border_1()
        .border_color(ring(cx))
        .bg(card_fill(cx))
        .shadow(card_shadow(cx))
}

/// The field in a [`message_box`]: its text starts over the first icon under it.
pub fn message_field() -> Div {
    div()
        .mx(px(BOT_PAD - INPUT_INSET - row_start(BOT_PAD)))
        .text_size(px(text::BODY))
}

/// Send, Stop, the mic, ✕ and ✓: a control's square, for the caller to fill.
pub fn square(id: impl Into<ElementId>) -> Stateful<Div> {
    div()
        .id(id)
        .size(px(CONTROL))
        .flex_none()
        .rounded_control()
        .flex()
        .items_center()
        .justify_center()
}

/// How many of the five bars an effort fills.
pub fn effort_level(effort: Effort) -> usize {
    match effort {
        Effort::Off => 0,
        Effort::Minimal | Effort::Low => 1,
        Effort::Medium => 2,
        Effort::High => 3,
        Effort::XHigh => 4,
        Effort::Max => 5,
    }
}

/// An effort as a five-bar signal: the first [`effort_level`] bars dark, the rest faint; all
/// five in the accent at Max.
pub fn effort_bars(effort: Effort, cx: &App) -> Div {
    let theme = cx.theme();
    let n = effort_level(effort);
    let on = if effort == Effort::Max {
        palette::accent(cx)
    } else {
        theme.foreground.opacity(0.85)
    };
    let off = theme.foreground.opacity(if dark(cx) { 0.22 } else { 0.17 });
    h_flex()
        .flex_none()
        .h(px(12.))
        .items_end()
        .gap(px(1.5)) // scale: ok, a glyph's bars
        .children(
            [4.5f32, 6.5, 8.5, 10.5, 12.]
                .into_iter()
                .enumerate()
                .map(move |(i, h)| {
                    div()
                        .w(px(2.))
                        .h(px(h))
                        .rounded_t(px(radius::FULL))
                        .bg(if i < n { on } else { off })
                }),
        )
}

#[cfg(test)]
mod tests {
    use super::effort_level;
    use trek_core::Effort;

    #[test]
    fn effort_bars_climb_with_effort() {
        let levels: Vec<usize> = Effort::ALL.iter().map(|e| effort_level(*e)).collect();
        assert_eq!(levels, vec![0, 1, 1, 2, 3, 4, 5]);
    }
}
