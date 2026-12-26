//! The Browser's own surfaces for what pages ask: the bar above the page (a dialog, a permission,
//! a link for another app; `asks.rs` words them) and the sheet a popup shows in over the page
//! that opened it (Google's sign-in window, say).

use super::asks::{self, Above, Ask, AskKind, Reply};
use super::{BrowserPanel, Tab, bar, host_of, tool_button};
use crate::assets::Lucide;
use crate::fluent;
use crate::scale::{radius, text, to_rems};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use trek_i18n::t;

impl BrowserPanel {
    /// The front tab's oldest ask, as a bar above its page (`None`: it asks nothing).
    pub(super) fn ask_bar(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let ask = self.asks.iter().find(|a| a.tab == self.active)?.clone();
        if let AskKind::Prompt { default, .. } = &ask.kind
            && self.prompt.as_ref().is_none_or(|(id, ..)| *id != ask.id)
        {
            let input = cx.new(|cx| InputState::new(window, cx));
            input.update(cx, |s, cx| {
                s.set_value(default.clone(), window, cx);
                s.focus(window, cx);
                s.select_all(window, cx);
            });
            // Enter answers, as the dialog's default button would.
            let asked = ask.clone();
            let sub = cx.subscribe_in(
                &input,
                window,
                move |this, input, event: &InputEvent, _, cx| {
                    if let InputEvent::PressEnter { .. } = event {
                        let text = input.read(cx).value().to_string();
                        this.answer_drawn_ask(&asked, Reply::Text(text), cx);
                    }
                },
            );
            self.prompt = Some((ask.id, input, sub));
        }
        let icon = match &ask.kind {
            AskKind::Alert(_) | AskKind::Confirm(_) | AskKind::Prompt { .. } => {
                Lucide::MessageSquare
            }
            AskKind::Camera | AskKind::CameraAndMicrophone => Lucide::Camera,
            AskKind::Microphone => Lucide::Mic,
            AskKind::Location => Lucide::Compass,
            AskKind::OpenApp { .. } => Lucide::SquareArrowOutUpRight,
            AskKind::OpenFile { .. } => Lucide::FileText,
        };
        let (no, yes) = ask.buttons();
        let prompt = matches!(ask.kind, AskKind::Prompt { .. })
            .then(|| self.prompt.as_ref().map(|(_, input, _)| input.clone()))
            .flatten();
        let reply_yes = prompt.clone();
        let (asked_no, asked_yes) = (ask.clone(), ask.clone());
        let buttons = h_flex()
            .flex_none()
            .gap(px(8.))
            .children(no.map(|label| {
                Button::new("browser-ask-no")
                    .small()
                    .ghost()
                    .label(label)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.answer_drawn_ask(&asked_no, Reply::No, cx)
                    }))
            }))
            .child(
                Button::new("browser-ask-yes")
                    .small()
                    .primary()
                    .label(yes)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let reply = match &reply_yes {
                            Some(input) => Reply::Text(input.read(cx).value().to_string()),
                            None => Reply::Yes,
                        };
                        this.answer_drawn_ask(&asked_yes, reply, cx);
                    })),
            );
        Some(
            bar::bar("browser-ask", cx)
                .flex_col()
                .py(px(8.))
                .child(
                    h_flex()
                        .gap(px(8.))
                        .child(bar::mark(icon, cx))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .font_weight(FontWeight::MEDIUM)
                                .child(ask.headline()),
                        )
                        .child(buttons),
                )
                .children(ask.message().filter(|m| !m.trim().is_empty()).map(|m| {
                    div()
                        .id("browser-ask-message")
                        .pl(px(20.)) // scale: ok, under the words, past the mark
                        .max_h(px(96.))
                        .overflow_y_scroll()
                        .whitespace_normal()
                        .child(m.to_string())
                }))
                .children(prompt.map(|input| {
                    div()
                        .pl(px(20.)) // scale: ok, under the words, past the mark
                        .child(Input::new(&input).small())
                }))
                .into_any_element(),
        )
    }

    /// The user's click (or Enter) on the bar that shows `ask`: its answer, once the bar has been
    /// there long enough (`Settling`).
    fn answer_drawn_ask(&mut self, ask: &Ask, reply: Reply, cx: &mut Context<Self>) {
        let drawn = Above::Ask(ask.clone());
        if self.above.takes_click(&drawn, std::time::Instant::now())
            && let Some(ix) = self.asks.iter().position(|a| a == ask)
        {
            self.answer_ask(ix, reply, cx);
        }
    }

    /// The questions above the page are drawn now, under `strips`: their wait starts if they
    /// aren't the ones before.
    pub(super) fn questions_drawn(&mut self, strips: Vec<Above>, cx: &mut Context<Self>) {
        let mut above = strips;
        above.extend(
            self.asks
                .iter()
                .find(|a| a.tab == self.active)
                .cloned()
                .map(Above::Ask),
        );
        #[cfg(target_os = "macos")]
        above.extend(self.passkey_drawn().or_else(|| self.password_drawn()));
        #[cfg(target_os = "linux")]
        above.extend(self.password_drawn());
        let changed = self.above.draw(above, std::time::Instant::now());
        // The Extensions page is under them, and moves with them.
        if changed && let Some((page, _)) = &self.extensions {
            page.update(cx, |page, _| page.moved());
        }
    }

    /// Answer the front tab's oldest ask (the one the bar shows): the shots driver's.
    #[cfg(feature = "shots")]
    pub(super) fn answer_front_ask(&mut self, reply: Reply, cx: &mut Context<Self>) {
        if let Some(ix) = self.asks.iter().position(|a| a.tab == self.active) {
            self.answer_ask(ix, reply, cx);
        }
    }

    /// Popup `tab` as a sheet: the size its page asked for, centred where its opener's page
    /// was, under a header with its title, its site, and a way to make it a tab or close it.
    /// The opener's own view is hidden meanwhile (a native view can't be drawn over), so the
    /// sheet sits on a plain backdrop.
    pub(super) fn sheet_view(
        &self,
        tab: &Tab,
        size: (f64, f64),
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        let area = self.area.get().size;
        let area = if area.width > px(0.) {
            (
                f64::from(f32::from(area.width)),
                f64::from(f32::from(area.height)),
            )
        } else {
            (size.0 + 48., size.1 + 84.)
        };
        let (w, h) = asks::sheet_size(size, area);
        let id = tab.id;
        let shown = Self::shown_address(tab);
        let secure = shown.starts_with("https://");
        let site = host_of(&shown).unwrap_or_default();
        let title = tab.page.label().shown().into_owned();
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(theme.foreground.opacity(0.05))
            .child(
                v_flex()
                    .id("browser-sheet")
                    .w(px(w as f32))
                    .h(px(h as f32 + 36.))
                    .max_w_full()
                    .max_h_full()
                    .rounded(px(fluent::surface(radius::CARD)))
                    .overflow_hidden()
                    .border_1()
                    .border_color(theme.border)
                    .bg(theme.background)
                    .when(!fluent::WINDOWS, |el| el.shadow_lg())
                    .when(fluent::WINDOWS, |el| {
                        el.shadow(fluent::flyout_shadow(Vec::new(), cx))
                    })
                    .child(
                        h_flex()
                            .flex_none()
                            .h(px(36.))
                            .pl(px(12.))
                            .pr(px(4.))
                            .gap(px(8.))
                            .text_size(to_rems(text::META))
                            .border_b_1()
                            .border_color(theme.border)
                            .child(
                                Icon::new(if secure {
                                    Lucide::Lock
                                } else {
                                    Lucide::AppWindow
                                })
                                .xsmall()
                                .text_color(theme.muted_foreground),
                            )
                            .child(
                                h_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .gap(px(6.))
                                    .child(div().min_w_0().truncate().child(title))
                                    .when(!site.is_empty(), |el| {
                                        el.child(
                                            // Whole as long as it fits: the title gives way first.
                                            // Then it loses its start, as in the address field.
                                            div()
                                                .flex_none()
                                                .max_w_full()
                                                .overflow_hidden()
                                                .whitespace_nowrap()
                                                .text_ellipsis_start()
                                                .text_color(theme.muted_foreground)
                                                .child(site),
                                        )
                                    }),
                            )
                            .child(
                                h_flex()
                                    .flex_none()
                                    .gap(px(2.))
                                    // A site's panel has no tabs to show it among.
                                    .when(self.site.is_none(), |el| {
                                        el.child(
                                            tool_button(
                                                "browser-sheet-tab",
                                                Lucide::Maximize2,
                                                t!("browser-sheet-tab"),
                                            )
                                            .on_click(
                                                cx.listener(move |this, _, _, cx| {
                                                    if let Some(tab) = this.tab_mut(id) {
                                                        tab.sheet = None;
                                                    }
                                                    cx.notify();
                                                }),
                                            ),
                                        )
                                    })
                                    .child(
                                        tool_button(
                                            "browser-sheet-close",
                                            Lucide::X,
                                            t!("palette-close"),
                                        )
                                        .on_click(
                                            cx.listener(move |this, _, window, cx| {
                                                this.close_tab(id, window, cx)
                                            }),
                                        ),
                                    ),
                            ),
                    )
                    .child(div().flex_1().min_h_0().child(Self::page_view(tab, cx))),
            )
            .into_any_element()
    }
}
