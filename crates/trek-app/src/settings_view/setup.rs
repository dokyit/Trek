//! Settings › Get Set Up: the setup checklist (`setup::checklist`). Each item opens its
//! onboarding step alone, with Done back here; what's set up, or was settled with Done, is ticked
//! off. Nothing on it is needed to start a thread.
//!
//! The page is listed while something's left on it, or until the user presses Finish setup
//! (`Workspace::setup_left`). The card under a new thread counts the same list and goes with it,
//! or sooner, once every step left was opened. After that it's opened from General › System.

use super::SettingsView;
use crate::scale::text;
use crate::ui;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _, h_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use trek_i18n::t;

impl SettingsView {
    pub(super) fn get_set_up_page(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let items = crate::setup::checklist_here(self.workspace.read(cx));
        let done = items.iter().filter(|i| i.done).count();
        let muted = cx.theme().muted_foreground;
        let left = self.workspace.read(cx).setup_left();
        let green = crate::palette::emerald(cx);
        let mut rows = vec![];
        for item in &items {
            let step = item.step;
            let ws = self.workspace.clone();
            let open = Button::new(SharedString::from(format!("setup-item-{}", step.key())))
                .small()
                .when(!item.done, |b| b.outline())
                .when(item.done, |b| b.ghost())
                .label(if item.done {
                    t!("settings-open")
                } else {
                    t!("connections-set-up")
                })
                .on_click(move |_, _, cx| ws.update(cx, |ws, cx| ws.open_setup_step(step, cx)));
            let control = h_flex()
                .gap(px(8.))
                .when(item.done, |el| {
                    el.child(
                        h_flex()
                            .id(SharedString::from(format!("setup-done-{}", step.key())))
                            .test_support()
                            .gap(px(6.))
                            .text_size(px(text::BODY))
                            .text_color(green)
                            .child(Icon::new(IconName::Check).size(px(13.)).text_color(green))
                            .child(t!("settings-setup-done")),
                    )
                })
                .child(open);
            rows.push(Self::row(
                item.title.clone(),
                item.detail.clone(),
                control,
                cx,
            ));
        }
        let progress = if done == items.len() {
            t!("settings-setup-all-done")
        } else {
            t!("settings-setup-progress", done = done, total = items.len())
        };
        let header = h_flex()
            .pb(px(12.))
            .gap(px(8.))
            .child(
                div()
                    .id("setup-progress")
                    .test_support()
                    .flex_1()
                    .text_size(px(text::BODY))
                    .text_color(muted)
                    .child(progress),
            )
            .child(
                Button::new("setup-from-start")
                    .small()
                    .ghost()
                    .label(t!("settings-setup-step-by-step"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.workspace
                            .update(cx, |ws, cx| ws.open_onboarding(None, cx))
                    })),
            )
            .when(left, |el| {
                el.child(
                    Button::new("setup-finish")
                        .small()
                        .outline()
                        .label(t!("settings-setup-finish"))
                        .tooltip(t!("settings-setup-finish-note"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.workspace.update(cx, |ws, cx| ws.hide_setup(cx))
                        })),
                )
            });
        vec![header.into_any_element(), ui::group(rows, cx)]
    }
}
