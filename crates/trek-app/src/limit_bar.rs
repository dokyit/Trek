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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Warning {
    Low,
    Critical,
}

fn warning(left: f32) -> Option<Warning> {
    if left <= 10. {
        Some(Warning::Critical)
    } else if left <= 30. {
        Some(Warning::Low)
    } else {
        None
    }
}

pub fn tint(left: f32, normal: Hsla, cx: &App) -> Hsla {
    match warning(left) {
        Some(Warning::Critical) => crate::palette::red(cx),
        Some(Warning::Low) => crate::palette::caution(cx),
        None => normal,
    }
}

pub fn pause_tint(cleared: bool, wrapped: bool, cx: &App) -> Hsla {
    if cleared {
        cx.theme().muted_foreground
    } else if wrapped {
        crate::palette::caution(cx)
    } else {
        crate::palette::red(cx)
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

#[cfg(test)]
mod tests {
    use super::{Warning, warning};

    #[test]
    fn warnings_follow_remaining_allowance() {
        assert_eq!(warning(31.), None);
        assert_eq!(warning(30.), Some(Warning::Low));
        assert_eq!(warning(11.), Some(Warning::Low));
        assert_eq!(warning(10.), Some(Warning::Critical));
        assert_eq!(warning(0.), Some(Warning::Critical));
    }

    #[test]
    fn saved_usage_notices_keep_their_original_translations() {
        use trek_i18n::{Said, said};
        for note in [
            said!("notice-usage-limit", limit = "Weekly", percent = "91"),
            said!(
                "notice-usage-limit-resets",
                limit = "Weekly",
                percent = "91",
                at = "12:00"
            ),
        ] {
            let saved = serde_json::to_string(&note).unwrap();
            let restored: Said = serde_json::from_str(&saved).unwrap();
            assert!(
                restored
                    .everywhere()
                    .any(|text| text.contains("91% utilizzato"))
            );
        }
    }
}
