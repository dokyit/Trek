//! What the Usage card and the context card draw alike for a plan's limits: a provider's header
//! and the mark of an even pace on a limit's bar.

use crate::scale::{text, to_rems};
use crate::ui::{self, Tip as _};
use gpui_kit::component::{ActiveTheme as _, StyledExt as _, h_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use trek_core::AgentId;
use trek_i18n::t;

/// Providers report spent quota. Plan indicators show the remaining allowance.
pub fn remaining(used: f32) -> f32 {
    (100. - used).clamp(0., 100.)
}

pub fn tint(left: f32, normal: Hsla, cx: &App) -> Hsla {
    if left <= 10. {
        crate::palette::red(cx)
    } else if left <= 30. {
        crate::palette::caution(cx)
    } else {
        normal
    }
}

/// The most of a header its plan takes beside an account's label, which gives way first.
const PLAN_SHARE: f32 = 0.4;

/// A provider's header: its logo and name, the account's label ("Default", "Work") and its plan.
/// One line, whatever they say: the label shortens first, then a plan too long for what's left
/// ("ChatGPT Enterprise cbp usage based"), each with its full words as a tip.
pub fn provider_header(
    agent: &AgentId,
    label: Option<String>,
    plan: Option<String>,
    cx: &App,
) -> Div {
    let muted = cx.theme().muted_foreground;
    let quiet = move |id: &'static str, size: f32, words: String| {
        div()
            .id(id)
            .tip(words.clone())
            .test_support()
            .min_w_0()
            .truncate()
            .text_size(to_rems(size))
            .text_color(muted)
            .child(words)
    };
    let beside_label = label.is_some();
    h_flex()
        .gap_2()
        .child(div().flex_none().child(ui::agent_logo(agent, px(16.), cx)))
        .child(
            div()
                .flex_none()
                .text_size(to_rems(text::LABEL))
                .font_medium()
                .child(agent.display_name()),
        )
        .when_some(label, |el, label| {
            el.child(quiet("usage-account-name", text::LABEL, label))
        })
        .child(div().flex_1())
        .when_some(plan, |el, plan| {
            el.child(
                quiet("usage-account-plan", text::META, plan).when(beside_label, |el| {
                    el.flex_none().max_w(relative(PLAN_SHARE))
                }),
            )
        })
}

/// The mark's colours over a bar: a line of the text's colour inside a halo of the page's, so it
/// shows over the track and over a fill of any colour, light or dark (the warning fill's own colour
/// hid it before).
pub fn pace_mark_colors(cx: &App) -> (Hsla, Hsla) {
    let theme = cx.theme();
    (theme.foreground, theme.background)
}

/// Where an even pace would have a limit's window by now (`trek_agents::limits::pace`), as a
/// share of its bar. Mirror it for a bar showing what remains. For a `relative` bar. A wider
/// place than the line to hover, with a tip. `id` is the bar's own (its row and window), as bars
/// under one parent would otherwise share one tip.
pub fn pace_mark(id: impl Into<SharedString>, pace: f32, cx: &App) -> impl IntoElement {
    let (line, halo) = pace_mark_colors(cx);
    div()
        .id(id.into())
        .test_support()
        .absolute()
        .top(px(-3.))
        .bottom(px(-3.))
        .left(relative(pace.clamp(0., 1.)))
        .ml(px(-4.))
        .w(px(8.))
        .flex()
        .justify_center()
        .tip(t!("limit-even-pace"))
        .child(
            div()
                .h_full()
                .w(px(3.5))
                .rounded_full()
                .bg(halo.opacity(0.9))
                .flex()
                .justify_center()
                .child(div().h_full().w(px(1.5)).rounded_full().bg(line)),
        )
}
