//! "Muse can message · 52 min" over the composer, while the person lets Muse message this thread
//! without a card each time (`Workspace::muse_hour`), and the ✕ that ends it.

use super::Composer;
use crate::fluent::ControlExt as _;
use crate::scale::{radius, text};
use crate::ui::Tip as _;
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, h_flex};
use gpui_kit::*;
use std::time::Duration;

/// Less than this left is said to be a minute.
const MINUTE: Duration = Duration::from_secs(60);

/// "52 min", and never none while there's any.
pub(super) fn left(until: std::time::Instant) -> String {
    let left = until.saturating_duration_since(std::time::Instant::now());
    format!("{} min", left.max(MINUTE).as_secs().div_ceil(60))
}

impl Composer {
    /// The chip, and a redraw as its minutes go by: nothing else may redraw an idle thread's
    /// composer, and it has to go when the hour does.
    pub(super) fn muse_chip(&mut self, id: &str, cx: &mut Context<Self>) -> Option<AnyElement> {
        let ws = self.workspace.read(cx);
        let until = ws.muse_hour(id);
        let face = (ws.muse_bot()).map(|b| crate::bots::avatar(b, 16.));
        let Some(until) = until else {
            self.muse_tick = None;
            return None;
        };
        if self.muse_tick.is_none() {
            self.muse_tick = Some(cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor()
                        .timer(Duration::from_secs(15))
                        .await;
                    if this.update(cx, |_, cx| cx.notify()).is_err() {
                        return;
                    }
                }
            }));
        }
        let theme = cx.theme().clone();
        let thread = id.to_string();
        Some(
            h_flex()
                .id("muse-hour")
                .test_support()
                .flex_none()
                .h(px(crate::scale::height::REGULAR))
                .pl(px(8.))
                .pr(px(6.))
                .gap(px(6.))
                .items_center()
                .rounded_control()
                .bg(crate::pr_card::chip_fill(cx))
                .border_1()
                .border_color(crate::pr_card::chip_border(cx))
                .text_size(px(text::BODY))
                .children(face)
                .child(div().text_color(theme.foreground).child("Muse can message"))
                .child(div().text_color(theme.muted_foreground).child(left(until)))
                .child(
                    div()
                        .id("muse-hour-end")
                        .test_support()
                        .aria_label("Have Muse ask again")
                        .tip("Have Muse ask again")
                        .flex_none()
                        .size(px(16.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(radius::TAG))
                        .cursor_pointer()
                        .hover(|s| s.bg(theme.foreground.opacity(0.08)))
                        .child(
                            Icon::new(IconName::Close)
                                .size(px(10.))
                                .text_color(theme.muted_foreground.opacity(0.7)),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.workspace
                                .update(cx, |ws, cx| ws.muse_end_hour(&thread, cx));
                            cx.notify();
                        })),
                )
                .into_any_element(),
        )
    }
}
