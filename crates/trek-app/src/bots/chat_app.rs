//! A chat app's bot (Telegram) as a way in to one of Trek's bots: who answers, who is paired,
//! the card that pairs someone (a code, as a link and a QR), how reading it goes, and whether
//! approvals can be answered in the chat (`crate::workspace::bot_gateway`).

use super::{BotsView, Click, avatar, banner, caption, clock, control_row, dot, section};
use crate::scale::{radius, text, to_rems};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use trek_core::bots::{Bot, Platform};
use trek_i18n::t;

/// A QR square's side in the pairing card, in points.
const QR_MODULE: f32 = 3.5;

impl BotsView {
    /// The Trek bot that answers for `bot`, by name.
    fn answers_name(&self, bot: &Bot, cx: &App) -> Option<String> {
        let ws = self.workspace.read(cx);
        bot.link
            .as_ref()
            .and_then(|l| l.answers.as_deref())
            .and_then(|a| ws.bot(a))
            .map(|b| b.name.clone())
    }

    /// Who answers `bot`'s chats: a menu of Trek's bots and the user; with no Trek bot yet, the
    /// way to make one.
    fn answers_picker(&self, bot: &Bot, id: &'static str, cx: &mut Context<Self>) -> AnyElement {
        let treks: Vec<(String, String)> = self
            .workspace
            .read(cx)
            .bots
            .bots
            .iter()
            .filter(|b| b.platform == Platform::Trek)
            .map(|b| (b.id.clone(), b.name.clone()))
            .collect();
        if treks.is_empty() {
            return Button::new(id)
                .small()
                .outline()
                .label("New bot")
                .on_click(cx.listener(|this, _, window, cx| this.start_hiring(window, cx)))
                .into_any_element();
        }
        let now = bot.link.as_ref().and_then(|l| l.answers.clone());
        let label = self
            .answers_name(bot, cx)
            .unwrap_or_else(|| "You, from Trek".into());
        let ws = self.workspace.downgrade();
        let bid = bot.id.clone();
        Button::new(id)
            .small()
            .outline()
            .label(label)
            .dropdown_caret(true)
            .dropdown_menu(move |mut menu, _, _| {
                for (tid, name) in &treks {
                    let (ws, bid, tid2) = (ws.clone(), bid.clone(), tid.clone());
                    menu = menu.item(
                        PopupMenuItem::new(name.clone())
                            .checked(now.as_deref() == Some(tid.as_str()))
                            .on_click(move |_, _, cx| {
                                let _ = ws.update(cx, |ws, cx| {
                                    ws.bot_set_answers(&bid, Some(tid2.clone()), cx)
                                });
                            }),
                    );
                }
                let (ws, bid) = (ws.clone(), bid.clone());
                menu.separator().item(
                    PopupMenuItem::new("You, from Trek")
                        .checked(now.is_none())
                        .on_click(move |_, _, cx| {
                            let _ = ws.update(cx, |ws, cx| ws.bot_set_answers(&bid, None, cx));
                        }),
                )
            })
            .into_any_element()
    }

    /// The card that pairs someone with `bot`: the link as a QR and a button, and the code to
    /// type instead.
    fn pair_card(&self, bot: &Bot, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let app = bot.platform.label();
        let (code, link) = self.workspace.update(cx, |ws, _| {
            let code = ws.bot_pair_code(&bot.id);
            (code, ws.bot_pair_link(bot))
        });
        let (open, copy) = (link.clone(), link.clone());
        h_flex()
            .id("bot-pair-card")
            .test_support()
            .items_start()
            .gap(px(16.))
            .p(px(16.))
            .rounded(px(crate::fluent::surface(radius::CARD)))
            .border_1()
            .border_color(theme.foreground.opacity(0.09))
            .child(
                div()
                    .id("bot-pair-qr")
                    .test_support()
                    .flex_none()
                    .child(crate::settings_view::mobile::qr(&link, QR_MODULE)),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(6.))
                    .child(
                        div()
                            .text_size(px(text::BODY))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(format!("Pair your {app}")),
                    )
                    .child(caption(
                        format!(
                            "Scan this with your phone, or open the link where {app} is. Then press Start."
                        ),
                        cx,
                    ))
                    .child(
                        div()
                            .id("bot-pair-code")
                            .test_support()
                            .pt(px(2.))
                            .font_family(theme.mono_font_family.clone())
                            .text_size(px(text::HEADING))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(code.shown()),
                    )
                    .child(caption(
                        format!(
                            "Or send this code to {}. It works once, until {}.",
                            bot.detail,
                            clock(code.until)
                        ),
                        cx,
                    ))
                    .child(
                        h_flex()
                            .flex_wrap()
                            .pt(px(2.))
                            .gap(px(8.))
                            .child(
                                Button::new("bot-pair-open")
                                    .small()
                                    .primary()
                                    .label(format!("Open {app}"))
                                    .on_click(move |_, _, cx| cx.open_url(&open)),
                            )
                            .child(
                                Button::new("bot-pair-copy")
                                    .small()
                                    .outline()
                                    .label("Copy link")
                                    .on_click(move |_, _, cx| {
                                        cx.write_to_clipboard(ClipboardItem::new_string(
                                            copy.clone(),
                                        ))
                                    }),
                            ),
                    ),
            )
            .into_any_element()
    }

    /// What a chat app's bot says with no chat open: who answers, and how to pair (or, once
    /// someone is, that it's ready).
    pub(super) fn chat_app_hello(&self, bot: &Bot, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let app = bot.platform.label();
        let people = bot
            .link
            .as_ref()
            .map(|l| l.people.clone())
            .unwrap_or_default();
        let answers = self.answers_name(bot, cx);
        let line = match (&answers, people.first()) {
            (Some(a), Some(p)) => format!(
                "Paired with {}. Write to {} in {app}, and {a} does the work here and answers there.",
                p.name, bot.detail
            ),
            (Some(a), None) => format!(
                "Write to {} from {app}, and {a} does the work on this computer and answers there.",
                bot.name
            ),
            (None, _) => format!(
                "Pick which of your bots answers {}. Until then its messages show here, and you answer as the bot.",
                bot.name
            ),
        };
        let picker = self.answers_picker(bot, "bot-answers-hello", cx);
        // Pairing goes through the bot's messages: while another program takes them, a code
        // sent or a Start pressed never reaches Trek, so the card waits for Take over.
        let read_elsewhere = self.workspace.read(cx).bots.conflicts.contains_key(&bot.id);
        let card = (!read_elsewhere
            && (people.is_empty() || self.pairing.as_deref() == Some(bot.id.as_str())))
        .then(|| self.pair_card(bot, cx));
        v_flex()
            .id("bot-hello")
            .test_support()
            .w_full()
            .pt(px(32.))
            .items_center()
            .gap(px(8.))
            .child(avatar(bot, 72.))
            .child(
                div()
                    .text_size(px(text::HEADING))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(bot.name.clone()),
            )
            .child(
                div()
                    .max_w(px(440.))
                    .text_center()
                    .text_size(px(text::BODY))
                    .text_color(theme.muted_foreground)
                    .child(line),
            )
            .child(
                h_flex()
                    .gap(px(8.))
                    .child(
                        div()
                            .text_size(px(text::LABEL))
                            .text_color(theme.muted_foreground)
                            .child("Answered by"),
                    )
                    .child(picker),
            )
            .when_some(card, |el, card| {
                el.child(div().pt(px(8.)).w_full().max_w(px(520.)).child(card))
            })
            .into_any_element()
    }

    /// The line over a chat app's chat: who answers it here, with its thread; or, for someone
    /// who isn't paired, the way to pair them.
    pub(super) fn chat_strip(
        &self,
        bot: &Bot,
        chat: Option<&str>,
        conversations: &[(String, String, i64)],
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let chat = chat?;
        let link = bot.link.as_ref()?;
        let answers = self.answers_name(bot, cx)?;
        let title = conversations
            .iter()
            .find(|(c, _, _)| c == chat)
            .map(|(_, t, _)| t.clone())
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| "this chat".into());
        let (answered, thread) = {
            let ws = self.workspace.read(cx);
            (
                ws.bot_answers_chat(bot, chat),
                ws.bot_chat_thread(bot, chat),
            )
        };
        if answered {
            let action = thread.map(|t| {
                (
                    "Open thread",
                    Box::new(cx.listener(move |this, _, _, cx| this.open_thread(t.clone(), cx)))
                        as Click,
                )
            });
            return Some(banner(
                "bot-chat-answered",
                format!("{answers} answers {title} here."),
                action,
                false,
                cx,
            ));
        }
        // A private chat's id is the person's: someone who wrote and isn't paired.
        if link.paired(chat) || chat.starts_with('-') {
            return None;
        }
        let (bid, user, name) = (bot.id.clone(), chat.to_string(), title.clone());
        Some(banner(
            "bot-chat-pair",
            format!("Pair {title} to let {answers} answer them."),
            Some((
                "Pair",
                Box::new(cx.listener(move |this, _, _, cx| {
                    this.workspace
                        .update(cx, |ws, cx| ws.bot_pair_person(&bid, &user, &name, cx));
                })) as Click,
            )),
            false,
            cx,
        ))
    }

    /// A chat app's bot in its settings: how reading it goes, who answers, who's paired, the
    /// pairing card, and approvals in the chat.
    pub(super) fn chat_app_section(
        &mut self,
        bot: &Bot,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let theme = cx.theme().clone();
        let app = bot.platform.label();
        let Some(link) = bot.link.clone() else {
            return vec![];
        };
        let (reading, trouble) = self.workspace.read(cx).bot_reading(bot);
        let mut out: Vec<AnyElement> = vec![section(app, cx)];
        out.push(
            h_flex()
                .id("bot-reading")
                .test_support()
                .gap(px(8.))
                .child(dot(if trouble {
                    crate::palette::failed(cx)
                } else if bot.paused {
                    theme.muted_foreground
                } else {
                    crate::palette::emerald(cx)
                }))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(px(text::LABEL))
                        .child(reading),
                )
                .into_any_element(),
        );
        out.push(control_row(
            "Answered by",
            format!("Who does the work when a paired person writes to it in {app}."),
            self.answers_picker(bot, "bot-answers", cx),
            cx,
        ));
        let approve_id = bot.id.clone();
        out.push(control_row(
            format!("Approve from {app}"),
            "Approvals and questions come to the chat with buttons, and to Trek as always. Whichever answers first settles it.",
            Switch::new("bot-approve-chat")
                .checked(link.approve)
                .small()
                .on_click(cx.listener(move |this, on: &bool, _, cx| {
                    let on = *on;
                    this.workspace
                        .update(cx, |ws, cx| ws.bot_set_approve(&approve_id, on, cx));
                }))
                .into_any_element(),
            cx,
        ));
        out.push(section(format!("People · {}", link.people.len()), cx));
        let mut rows: Vec<AnyElement> = vec![];
        for (i, p) in link.people.iter().enumerate() {
            let (bid, user) = (bot.id.clone(), p.user.clone());
            rows.push(
                h_flex()
                    .id(("bot-person", i))
                    .test_support()
                    .gap(px(8.))
                    .px(px(12.))
                    .py(px(8.))
                    .when(i > 0, |el| {
                        el.border_t_1().border_color(theme.foreground.opacity(0.06))
                    })
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(div().text_size(px(text::BODY)).child(p.label()))
                            .child(
                                div()
                                    .text_size(to_rems(text::META))
                                    .text_color(theme.muted_foreground)
                                    .child(t!(
                                        "bot-paired-ago",
                                        when = crate::time::relative(p.at)
                                    )),
                            ),
                    )
                    .child(
                        Button::new(("bot-unpair", i))
                            .xsmall()
                            .outline()
                            .destructive()
                            .label("Unpair")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.workspace
                                    .update(cx, |ws, cx| ws.bot_unpair(&bid, &user, cx));
                            })),
                    )
                    .into_any_element(),
            );
        }
        if !rows.is_empty() {
            out.push(
                v_flex()
                    .id("bot-people")
                    .test_support()
                    .rounded(px(crate::fluent::surface(radius::CARD)))
                    .border_1()
                    .border_color(theme.foreground.opacity(0.08))
                    .children(rows)
                    .into_any_element(),
            );
        }
        let open = link.people.is_empty() || self.pairing.as_deref() == Some(bot.id.as_str());
        let read_elsewhere = self.workspace.read(cx).bots.conflicts.contains_key(&bot.id);
        let open = open && !read_elsewhere;
        if open {
            out.push(self.pair_card(bot, cx));
        }
        if !link.people.is_empty() {
            let bid = bot.id.clone();
            out.push(
                h_flex()
                    .child(
                        Button::new("bot-pair")
                            .small()
                            .outline()
                            .label(if open { "Done" } else { "Pair someone else" })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.pairing = match this.pairing.as_deref() == Some(bid.as_str()) {
                                    true => None,
                                    false => Some(bid.clone()),
                                };
                                cx.notify();
                            })),
                    )
                    .into_any_element(),
            );
        }
        out
    }

    /// A Trek bot in its settings: the chat apps it's reached from, and the way to add one.
    pub(super) fn reached_section(&mut self, bot: &Bot, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = cx.theme().clone();
        let from = self.workspace.read(cx).bot_reached_from(&bot.id);
        let mut out: Vec<AnyElement> = vec![section("Chat apps", cx)];
        out.push(caption(
            format!(
                "Write to {} from your phone: it does the work on this computer and answers in the chat.",
                bot.name
            ),
            cx,
        ));
        for (i, b) in from.iter().enumerate() {
            let id = b.id.clone();
            let people = b.link.as_ref().map_or(0, |l| l.people.len());
            out.push(
                h_flex()
                    .id(("bot-reached", i))
                    .test_support()
                    .gap(px(8.))
                    .px(px(12.))
                    .py(px(8.))
                    .rounded(px(crate::fluent::surface(radius::CARD)))
                    .border_1()
                    .border_color(theme.foreground.opacity(0.08))
                    .child(avatar(b, 24.))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(div().truncate().text_size(px(text::BODY)).child(format!(
                                "{} · {}",
                                b.platform.label(),
                                b.name
                            )))
                            .child(
                                div()
                                    .text_size(to_rems(text::META))
                                    .text_color(theme.muted_foreground)
                                    .child(match people {
                                        0 => "Nobody paired yet".to_string(),
                                        1 => "1 person paired".to_string(),
                                        n => format!("{n} people paired"),
                                    }),
                            ),
                    )
                    .child(
                        Button::new(("bot-reached-open", i))
                            .xsmall()
                            .outline()
                            .label("Open")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.settings = false;
                                this.pick(id.clone(), cx);
                            })),
                    )
                    .into_any_element(),
            );
        }
        let me = bot.id.clone();
        out.push(
            h_flex()
                .child(
                    Button::new("bot-connect-telegram")
                        .small()
                        .outline()
                        .label("Connect Telegram")
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.start_connecting(window, cx);
                            this.connect_for = Some(me.clone());
                            if let Some(a) = this.adding.as_mut() {
                                a.platform = Some(Platform::Telegram);
                            }
                            cx.notify();
                        })),
                )
                .into_any_element(),
        );
        out
    }
}
