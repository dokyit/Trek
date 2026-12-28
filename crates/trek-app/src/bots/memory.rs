//! A Trek bot's memory in its settings: what it has learned, pinned notes first, each to pin,
//! edit or forget, and a field to add one. Kept on this computer only
//! (`trek_core::bots::memory`).

use super::{BotsView, caption, section};
use crate::scale::{radius, text, to_rems};
use crate::ui;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::{ActiveTheme as _, Selectable as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use trek_core::bots::Bot;
use trek_i18n::t;

impl BotsView {
    pub(super) fn memory_section(&mut self, bot: &Bot, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = cx.theme().clone();
        let memory = self.workspace.read(cx).bot_memory(&bot.id);
        let notes: Vec<_> = memory.ordered().into_iter().cloned().collect();
        let mut out: Vec<AnyElement> = vec![section(t!("bot-memory", count = notes.len()), cx)];
        out.push(caption(t!("bot-memory-note", bot = &bot.name), cx));
        let mut rows: Vec<AnyElement> = vec![];
        if notes.is_empty() {
            rows.push(
                div()
                    .px(px(12.))
                    .py(px(8.))
                    .text_size(px(text::LABEL))
                    .text_color(theme.muted_foreground)
                    .child(t!("bot-memory-none", bot = &bot.name))
                    .into_any_element(),
            );
        }
        for (i, n) in notes.iter().enumerate() {
            let editing = self.memory_editing.as_deref() == Some(n.id.as_str());
            let (bid, nid) = (bot.id.clone(), n.id.clone());
            let row = h_flex()
                .id(("memory-note", i))
                .test_support()
                .gap(px(8.))
                .px(px(12.))
                .py(px(8.))
                .when(i > 0, |el| {
                    el.border_t_1().border_color(theme.foreground.opacity(0.06))
                })
                .child({
                    let (bid, nid) = (bid.clone(), nid.clone());
                    let pinned = n.pinned;
                    ui::icon_button(
                        ("memory-pin", i),
                        if pinned {
                            crate::assets::Lucide::Pin
                        } else {
                            crate::assets::Lucide::PinOff
                        },
                        if pinned {
                            t!("bot-memory-unpin")
                        } else {
                            t!("bot-memory-pin")
                        },
                    )
                    .selected(pinned)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.workspace
                            .update(cx, |ws, cx| ws.bot_memory_pin(&bid, &nid, !pinned, cx));
                    }))
                });
            let row = if editing {
                let (bid2, nid2) = (bid.clone(), nid.clone());
                row.child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(Input::new(&self.fields.memory_edit).small()),
                )
                .child(
                    Button::new(("memory-save", i))
                        .xsmall()
                        .outline()
                        .label(t!("connections-save"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let text = this.fields.memory_edit.read(cx).value().to_string();
                            this.workspace
                                .update(cx, |ws, cx| ws.bot_memory_edit(&bid2, &nid2, &text, cx));
                            this.memory_editing = None;
                            cx.notify();
                        })),
                )
                .child(
                    Button::new(("memory-cancel", i))
                        .xsmall()
                        .ghost()
                        .label(t!("connections-cancel"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.memory_editing = None;
                            cx.notify();
                        })),
                )
            } else {
                let text_ = n.text.clone();
                let (bid3, nid3) = (bid.clone(), nid.clone());
                row.child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .text_size(px(text::LABEL))
                                .line_height(relative(1.45))
                                .child(SharedString::from(n.text.clone())),
                        )
                        .child(
                            div()
                                .text_size(to_rems(text::META))
                                .text_color(theme.muted_foreground)
                                .child(match n.thread.is_some() {
                                    true => t!("bot-memory-learned", when = super::clock(n.at)),
                                    false => t!("bot-memory-added", when = super::clock(n.at)),
                                }),
                        ),
                )
                .child(
                    ui::icon_button(
                        ("memory-edit", i),
                        crate::assets::Lucide::Pencil,
                        t!("connections-edit"),
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.memory_editing = Some(nid3.clone());
                        let t = text_.clone();
                        this.fields
                            .memory_edit
                            .update(cx, |s, cx| s.set_value(t, window, cx));
                        cx.notify();
                    })),
                )
                .child(
                    ui::icon_button(
                        ("memory-forget", i),
                        crate::assets::Lucide::X,
                        t!("mobile-machine-forget"),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.workspace
                            .update(cx, |ws, cx| ws.bot_memory_forget(&bid3, &nid, cx));
                    })),
                )
            };
            rows.push(row.into_any_element());
        }
        out.push(
            v_flex()
                .id("bot-memory")
                .test_support()
                .rounded(px(crate::fluent::surface(radius::CARD)))
                .border_1()
                .border_color(theme.foreground.opacity(0.08))
                .children(rows)
                .into_any_element(),
        );
        let bid = bot.id.clone();
        out.push(
            h_flex()
                .flex_wrap()
                .gap(px(8.))
                .child(
                    div()
                        .id("memory-add")
                        .test_support()
                        .flex_1()
                        // Less than its example needs, and Add goes below it.
                        .flex_basis(px(322.))
                        .min_w_0()
                        .child(Input::new(&self.fields.memory_add).small()),
                )
                .child(
                    Button::new("memory-add-go")
                        .small()
                        .outline()
                        .label(t!("connections-add"))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.add_memory(&bid, window, cx)
                        })),
                )
                .into_any_element(),
        );
        out
    }

    pub(super) fn add_memory(&mut self, bot: &str, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.fields.memory_add.read(cx).value().to_string();
        if text.trim().is_empty() {
            return;
        }
        self.workspace
            .update(cx, |ws, cx| ws.bot_memory_add(bot, &text, cx));
        self.fields
            .memory_add
            .update(cx, |s, cx| s.set_value(String::new(), window, cx));
        cx.notify();
    }
}
