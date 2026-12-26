//! What a thread shows in place of its composer while another of the user's computers has it
//! (`workspace::carry`): where it is, and the way to it or back.

use super::{Composer, look};
use crate::fluent;
use crate::scale::{radius, text};
use crate::ui::{KeyboardReachable as _, Tip as _};
use crate::workspace::Route;
use crate::workspace::carry::{CarryBar, Stage};
use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _, StyledExt as _, WindowExt as _, h_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

/// The bar's words: what's so, and what follows from it.
fn words(bar: &CarryBar) -> (String, String) {
    let none = String::new();
    match bar {
        CarryBar::Moving { name, stage, .. } => (
            match stage {
                Stage::Packing => format!("Getting it ready for {name}…"),
                Stage::Sending(p) => format!("Sending it to {name}… {p}%"),
                Stage::Asking => format!("Starting it on {name}…"),
                // Until something comes, that computer is still packing it.
                Stage::Fetching(0) | Stage::Placing => format!("Bringing it back from {name}…"),
                Stage::Fetching(p) => format!("Bringing it back from {name}… {p}%"),
                Stage::Opening => "Opening it here…".into(),
            },
            match stage {
                Stage::Fetching(_) | Stage::Placing | Stage::Opening => none,
                _ => format!("Keep {} on", crate::words::words().this_computer),
            },
        ),
        CarryBar::There {
            name,
            reachable,
            lost,
            ..
        } => (
            format!("On {name}"),
            match (lost, reachable) {
                (Some(why), _) => why.clone(),
                (None, true) => format!("You can close {}", crate::words::words().this_computer),
                (None, false) => format!("{name} isn't answering"),
            },
        ),
        CarryBar::Unsure { name } => (
            format!("Waiting for {name}"),
            "It stopped answering before it said it has the thread".into(),
        ),
        CarryBar::GoingBack { name } => (format!("Going back to {name}"), none),
        CarryBar::BackThere { name } => (format!("Back on {name}"), none),
        CarryBar::Left { name } => (
            format!("{name} goes on without it"),
            "What was done here stays here".into(),
        ),
        CarryBar::Unknown => ("On another computer".into(), none),
    }
}

impl Composer {
    pub(super) fn carry_bar(
        &self,
        id: &str,
        bar: CarryBar,
        compact: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        let (title, detail) = words(&bar);
        let busy = matches!(bar, CarryBar::Moving { .. });
        let action = |key: &'static str, label: String, strong: bool| {
            div()
                .id(key)
                .keyboard_reachable(cx)
                .test_support()
                .flex_none()
                .h(px(26.))
                .px(px(10.))
                .flex()
                .items_center()
                .rounded(px(fluent::control(radius::CONTROL)))
                .cursor_pointer()
                .text_color(if strong {
                    theme.foreground
                } else {
                    theme.muted_foreground
                })
                .when(strong, |el| {
                    el.font_medium().bg(theme.foreground.opacity(0.06))
                })
                .hover(|s| {
                    s.bg(theme.foreground.opacity(0.1))
                        .text_color(theme.foreground)
                })
                .child(label)
        };
        let ws = self.workspace.clone();
        let mut actions: Vec<AnyElement> = vec![];
        let without = |name: &str| {
            let (ws, id, name) = (ws.clone(), id.to_string(), name.to_string());
            action("carry-take-back", "Go on here without it".into(), false)
                .on_click(move |_, window, cx| {
                    let (ws, id, name) = (ws.clone(), id.clone(), name.clone());
                    window.open_alert_dialog(cx, move |alert, _, _| {
                        let (ws, id) = (ws.clone(), id.clone());
                        alert
                            .title(format!("Go on here without {name}?"))
                            .description(format!(
                                "What was done on {name} stays there, and Trek can't bring it into this thread later."
                            ))
                            .confirm()
                            .ok_text("Go on here")
                            .on_ok(move |_, _, cx| {
                                ws.update(cx, |ws, cx| ws.carry_take_back(&id, cx));
                                true
                            })
                    });
                })
                .into_any_element()
        };
        match &bar {
            CarryBar::Moving {
                name, long: true, ..
            } => actions.push(without(name)),
            CarryBar::Moving { cancel: true, .. } => {
                let (ws, id) = (ws.clone(), id.to_string());
                actions.push(
                    action("carry-call-off", "Cancel".into(), false)
                        .on_click(move |_, _, cx| ws.update(cx, |ws, cx| ws.carry_cancel(&id, cx)))
                        .into_any_element(),
                );
            }
            CarryBar::There {
                name,
                open,
                reachable,
                lost,
                silent,
            } => {
                if lost.is_some() || !reachable || *silent {
                    actions.push(without(name));
                }
                if let Some(remote) = open.clone() {
                    let ws = ws.clone();
                    actions.push(
                        action("carry-open", "Open it there".into(), false)
                            .on_click(move |_, _, cx| {
                                ws.update(cx, |ws, cx| {
                                    ws.navigate(Route::Thread(remote.clone()), cx)
                                })
                            })
                            .into_any_element(),
                    );
                }
                if *reachable {
                    let (ws, id) = (ws.clone(), id.to_string());
                    actions.push(
                        action("carry-bring-back", "Bring it back".into(), true)
                            .on_click(move |_, _, cx| {
                                ws.update(cx, |ws, cx| ws.carry_bring_back(&id, cx))
                            })
                            .into_any_element(),
                    );
                }
            }
            CarryBar::Unsure { name } => actions.push(without(name)),
            CarryBar::Unknown => actions.push(without("the other computer")),
            CarryBar::GoingBack { .. } | CarryBar::Left { .. } => {
                let (ws, id) = (ws.clone(), id.to_string());
                let label = match &bar {
                    CarryBar::Left { .. } => "Go on here too",
                    _ => "Keep it here",
                };
                actions.push(
                    action("carry-keep", label.into(), false)
                        .on_click(move |_, _, cx| {
                            ws.update(cx, |ws, cx| ws.carry_keep_here(&id, cx))
                        })
                        .into_any_element(),
                );
            }
            CarryBar::Moving { .. } | CarryBar::BackThere { .. } => {}
        }
        let whole = SharedString::from(match detail.is_empty() {
            true => title.clone(),
            false => format!("{title}. {detail}"),
        });
        h_flex()
            .id("carry-bar")
            .test_support()
            .w_full()
            .min_h(px(48.))
            .pl(px(16.))
            .pr(px(10.))
            .gap(px(8.))
            .rounded(px(fluent::surface(radius::CARD)))
            .border_1()
            .border_color(theme.foreground.opacity(0.1))
            .bg(look::card_fill(cx))
            .text_size(px(text::BODY))
            .child(match busy {
                true => gpui_kit::component::spinner::Spinner::new()
                    .xsmall()
                    .color(theme.muted_foreground)
                    .into_any_element(),
                false => Icon::new(crate::assets::Lucide::ArrowLeftRight)
                    .small()
                    .text_color(theme.muted_foreground)
                    .into_any_element(),
            })
            .child(
                div()
                    .id("carry-title")
                    .test_support()
                    .flex_none()
                    .font_medium()
                    .text_color(theme.foreground)
                    .child(title),
            )
            .child(
                div()
                    .id("carry-detail")
                    .test_support()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(theme.muted_foreground)
                    .when(!compact, |el| el.child(detail))
                    .tip(whole.clone()),
            )
            .children(actions)
            .into_any_element()
    }
}
