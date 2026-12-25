//! The small Trek beside the welcome's words: three threads, one of them waiting for an answer.
//! A picture, not controls. Nothing in it takes the pointer or the keyboard, and a screen reader
//! hears one sentence for the whole of it. It's drawn from the theme's own colours, and in rems,
//! so it follows every theme and text size.

use crate::assets::Lucide;
use crate::composer::look;
use crate::palette;
use crate::scale::{radius, text, to_rems};
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use trek_core::AgentId;

/// The widest it's drawn, and the narrowest its lines still read well at.
pub(super) const WIDE: f32 = 660.;
pub(super) const NARROW: f32 = 560.;
/// How tall it is.
pub(super) const TALL: f32 = 432.;

/// What a screen reader says for it.
const SAID: &str = "A picture of Trek: three agents at work side by side, and one of them is \
                    waiting for you to choose a fix.";

/// Words in the picture: seen, and never read out one by one.
fn words(s: &'static str) -> Text {
    Text::new_inaccessible(SharedString::new_static(s))
}

/// Text at `size` that keeps to one line.
fn line(s: &'static str, size: f32, color: Hsla) -> Div {
    div()
        .min_w_0()
        .truncate()
        .text_size(to_rems(size))
        .text_color(color)
        .child(words(s))
}

/// A thread in the picture's list; the first is the one that's open, and waiting.
fn thread(agent: AgentId, title: &'static str, waiting: bool, cx: &App) -> Div {
    let theme = cx.theme();
    // A theme that marks agents by an initial would have it read out: only a logo is drawn.
    let logo = crate::themes::look(cx).marks == trek_core::themes::Marks::Logo;
    let name = match agent {
        AgentId::Codex => "Codex",
        _ => "Claude Code",
    };
    let state = h_flex().flex_none().gap(to_rems(6.));
    let state = if waiting {
        state
            .child(
                div()
                    .size(to_rems(6.))
                    .rounded_full()
                    .bg(palette::needs_you(cx)),
            )
            .child(line(
                "Waiting for you",
                text::LABEL,
                palette::needs_you_text(cx),
            ))
    } else {
        state
            .child(
                Icon::new(Lucide::LoaderCircle)
                    .size(to_rems(11.))
                    .text_color(palette::working(cx)),
            )
            .child(line("Working", text::LABEL, theme.muted_foreground))
    };
    h_flex()
        .items_start()
        .gap(to_rems(8.))
        .px(to_rems(8.))
        .py(to_rems(8.))
        .rounded(px(crate::fluent::surface(radius::BUTTON)))
        .border_1()
        .map(|el| {
            if waiting {
                el.bg(look::card_fill(cx))
                    .border_color(look::ring(cx))
                    .shadow(look::card_shadow(cx))
            } else {
                el.border_color(transparent_black())
            }
        })
        .when(logo, |el| {
            el.child(
                div()
                    .flex_none()
                    .pt(px(1.)) // scale: ok, centres the logo on its first line
                    .child(crate::ui::agent_logo(&agent, px(16.), cx)),
            )
        })
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .gap(to_rems(2.))
                .child(line(title, text::BODY, theme.foreground).font_medium())
                .child(
                    h_flex()
                        .justify_between()
                        .gap(to_rems(8.))
                        .child(line(name, text::LABEL, theme.muted_foreground).flex_none())
                        .child(state),
                ),
        )
}

/// One of the answers the waiting agent offers.
fn answer(title: &'static str, about: &'static str, cx: &App) -> Div {
    let theme = cx.theme();
    h_flex()
        .gap(to_rems(8.))
        .px(to_rems(12.))
        .py(to_rems(8.))
        .border_t_1()
        .border_color(look::hairline(cx))
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .gap(to_rems(2.))
                .child(line(title, text::BODY, theme.foreground).font_medium())
                .child(line(about, text::LABEL, theme.muted_foreground)),
        )
        .child(
            Icon::new(IconName::ChevronRight)
                .size(to_rems(13.))
                .text_color(theme.muted_foreground),
        )
}

/// The picture, as wide as its parent up to [`WIDE`].
pub(super) fn small_trek(cx: &App) -> AnyElement {
    let theme = cx.theme();
    let corner = |r: f32| px(crate::fluent::surface(r));
    let list = v_flex()
        .flex_none()
        .w(to_rems(252.))
        .px(to_rems(8.))
        .gap(to_rems(6.))
        .child(
            h_flex()
                .h(to_rems(40.))
                .px(to_rems(8.))
                .gap(to_rems(8.))
                .child(crate::brand::logo_mark(px(16.)))
                .child(line("Trek", text::BODY, theme.foreground).font_semibold()),
        )
        .child(thread(
            AgentId::ClaudeCode,
            "Fix the checkout timeout",
            true,
            cx,
        ))
        .child(thread(AgentId::Codex, "Write the release notes", false, cx))
        .child(thread(AgentId::ClaudeCode, "Update the docs", false, cx));
    let asked = h_flex().justify_end().child(
        div()
            .max_w(relative(0.8))
            .px(to_rems(12.))
            .py(to_rems(8.))
            .rounded(corner(radius::CARD))
            .bg(look::chip_fill(cx))
            .text_size(to_rems(text::BODY))
            .line_height(relative(1.45))
            .child(words(
                "Checkout times out when someone has a lot in their cart. Can you fix it?",
            )),
    );
    let said = div()
        .text_size(to_rems(text::BODY))
        .line_height(relative(1.45))
        .child(words(
            "Found it. Shipping prices load one item at a time, so a big cart runs past the \
             30-second limit.",
        ));
    let card = v_flex()
        .rounded(corner(radius::CARD))
        .bg(look::card_fill(cx))
        .border_1()
        .border_color(look::ring(cx))
        .shadow(look::card_shadow(cx))
        .child(
            line("Which fix do you want?", text::BODY, theme.foreground)
                .font_medium()
                .px(to_rems(12.))
                .py(to_rems(8.)),
        )
        .child(answer(
            "Load all the prices at once",
            "Faster for every cart. Changes 2 files.",
            cx,
        ))
        .child(answer(
            "Raise the limit to 60 seconds",
            "A quick change, but big carts stay slow.",
            cx,
        ));
    let field = h_flex()
        .justify_between()
        .gap(to_rems(8.))
        .pl(to_rems(12.))
        .pr(to_rems(8.))
        .h(to_rems(42.))
        .rounded(corner(radius::CARD))
        .bg(look::card_fill(cx))
        .border_1()
        .border_color(look::ring(cx))
        .child(line(
            "Or type your own answer",
            text::BODY,
            theme.muted_foreground,
        ))
        .child(
            h_flex()
                .flex_none()
                .justify_center()
                .size(to_rems(28.))
                .rounded_full()
                .bg(look::chip_fill(cx))
                .child(
                    Icon::new(IconName::ArrowUp)
                        .size(to_rems(14.))
                        .text_color(theme.muted_foreground),
                ),
        );
    let conversation =
        v_flex()
            .flex_1()
            .min_w_0()
            .pr(to_rems(8.))
            .pb(to_rems(8.))
            .child(h_flex().h(to_rems(40.)).px(to_rems(16.)).child(
                line("Fix the checkout timeout", text::BODY, theme.foreground).font_medium(),
            ))
            .child(
                v_flex()
                    .flex_1()
                    .min_h_0()
                    .justify_between()
                    .p(to_rems(16.))
                    .rounded(corner(radius::CARD))
                    .bg(theme.background)
                    .border_1()
                    .border_color(look::ring(cx))
                    .child(asked)
                    .child(said)
                    .child(card)
                    .child(field),
            );
    h_flex()
        .id("ob-picture")
        .test_support()
        .role(Role::Image)
        .aria_label(SAID)
        .items_stretch()
        .w_full()
        .max_w(to_rems(WIDE))
        .h(to_rems(TALL))
        .overflow_hidden()
        .cursor(CursorStyle::Arrow)
        .rounded(corner(radius::CARD))
        .bg(theme.background.blend(theme.sidebar))
        .border_1()
        .border_color(look::ring(cx))
        .shadow(look::menu_shadow(cx))
        .text_color(theme.foreground)
        .child(list)
        .child(conversation)
        .into_any_element()
}
