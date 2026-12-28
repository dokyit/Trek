//! What a thread shows in place of its composer while another of the user's computers has it
//! (`workspace::carry`): where it is, and the way to it or back.

use super::{Composer, look};
use crate::fluent;
use crate::scale::{height, radius, space, text};
use crate::ui::Tip as _;
use crate::workspace::Route;
use crate::workspace::carry::{CarryBar, Stage};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _, StyledExt as _, WindowExt as _, h_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use trek_i18n::t;

/// The bar's words: what's so, and what follows from it.
fn words(bar: &CarryBar) -> (String, String) {
    let none = String::new();
    match bar {
        CarryBar::Moving { name, stage, .. } => (
            match stage {
                Stage::Packing => t!("carry-packing", machine = name),
                Stage::Sending(p) => t!("carry-sending", machine = name, percent = *p),
                Stage::Asking => t!("carry-starting", machine = name),
                // Until something comes, that computer is still packing it.
                Stage::Fetching(0) | Stage::Placing => t!("carry-bringing", machine = name),
                Stage::Fetching(p) => {
                    t!("carry-bringing-percent", machine = name, percent = *p)
                }
                Stage::Opening => t!("carry-opening"),
            },
            match stage {
                Stage::Fetching(_) | Stage::Placing | Stage::Opening => none,
                _ => t!("carry-keep-on"),
            },
        ),
        CarryBar::There {
            name,
            reachable,
            lost,
            ..
        } => (
            t!("hub-source-on", machine = name),
            match (lost, reachable) {
                (Some(why), _) => why.shown().into_owned(),
                (None, true) => t!("carry-can-close"),
                (None, false) => t!("carry-no-answer", machine = name),
            },
        ),
        CarryBar::Unsure { name } => (t!("carry-waiting", machine = name), t!("carry-waiting-why")),
        CarryBar::GoingBack { name } => (t!("carry-going-back", machine = name), none),
        CarryBar::BackThere { name } => (t!("carry-back-there", machine = name), none),
        CarryBar::Left { name } => (t!("carry-left", machine = name), t!("carry-left-why")),
        CarryBar::Unknown => (t!("carry-elsewhere"), none),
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
        let action = |key: &'static str, label: String| Button::new(key).small().label(label);
        let ws = self.workspace.clone();
        let mut actions: Vec<AnyElement> = vec![];
        let mut back = None;
        // `None`: nothing says which computer it's on.
        let without = |name: Option<&String>| {
            let (ws, id, name) = (ws.clone(), id.to_string(), name.cloned());
            action("carry-take-back", t!("carry-without"))
                .ghost()
                .on_click(move |_, window, cx| {
                    let (ws, id, name) = (ws.clone(), id.clone(), name.clone());
                    window.open_alert_dialog(cx, move |alert, _, _| {
                        let (ws, id) = (ws.clone(), id.clone());
                        let (title, note) = match &name {
                            Some(name) => (
                                t!("carry-without-title", machine = name),
                                t!("carry-without-note", machine = name),
                            ),
                            None => (
                                t!("carry-without-title-unknown"),
                                t!("carry-without-note-unknown"),
                            ),
                        };
                        alert
                            .title(title)
                            .description(note)
                            .confirm()
                            .ok_text(t!("carry-without-go"))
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
            } => actions.push(without(Some(name))),
            CarryBar::Moving { cancel: true, .. } => {
                let (ws, id) = (ws.clone(), id.to_string());
                actions.push(
                    action("carry-call-off", t!("connections-cancel"))
                        .ghost()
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
                    actions.push(without(Some(name)));
                }
                if let Some(remote) = open.clone() {
                    let ws = ws.clone();
                    actions.push(
                        action("carry-open", t!("carry-open"))
                            .ghost()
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
                    back = Some(
                        action("carry-bring-back", t!("carry-bring-back"))
                            .outline()
                            .on_click(move |_, _, cx| {
                                ws.update(cx, |ws, cx| ws.carry_bring_back(&id, cx))
                            })
                            .into_any_element(),
                    );
                }
            }
            CarryBar::Unsure { name } => actions.push(without(Some(name))),
            CarryBar::Unknown => actions.push(without(None)),
            CarryBar::GoingBack { .. } | CarryBar::Left { .. } => {
                let (ws, id) = (ws.clone(), id.to_string());
                let label = match &bar {
                    CarryBar::Left { .. } => t!("carry-keep-too"),
                    _ => t!("carry-keep"),
                };
                actions.push(
                    action("carry-keep", label)
                        .ghost()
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
        // Where it is, and the buttons after it: under it once a narrow pane can't hold both.
        h_flex()
            .id("carry-bar")
            .test_support()
            .w_full()
            .flex_wrap()
            .p(px(space::L))
            .gap(px(space::M))
            .rounded(px(fluent::surface(radius::CARD)))
            .border_1()
            .border_color(look::ring(cx))
            .bg(look::card_fill(cx))
            .text_size(px(text::BODY))
            .child(
                h_flex()
                    .flex_1()
                    .min_w(px(180.))
                    .min_h(px(height::SMALL))
                    .gap(px(space::M))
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
                            .min_w_0()
                            .truncate()
                            .font_medium()
                            .text_color(theme.foreground)
                            .child(title)
                            .tip(whole.clone()),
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
                    ),
            )
            .child(
                h_flex()
                    .ml_auto()
                    .max_w_full()
                    .flex_wrap()
                    .justify_end()
                    .gap(px(space::M))
                    .when(!actions.is_empty(), |el| {
                        el.child(h_flex().gap(px(space::HAIR)).children(actions))
                    })
                    .children(back),
            )
            .into_any_element()
    }
}
