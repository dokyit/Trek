//! What starts a Trek bot by itself, in its settings (`bot-events`): an error that happens too
//! often, an email the owner is waiting for, a deadline that's near, two things at the same time. Each is
//! a switch, off until it's turned on, with the owner's sentence for what the bot should do. Only
//! what the bot was given something to read for is here. The rules are
//! `trek_core::bots::events`; `crate::workspace::bot_events` does the work.

use super::{BotsView, Field, caption, control_row, next_words, one_line, section};
use crate::scale::{radius, text};
use crate::workspace::Workspace;
use crate::workspace::staff_digest::Options;
use gpui_kit::component::button::Button;
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use trek_core::bots::Bot;
use trek_core::bots::events::{self, MOSTS, OVERS, On, Rule, Watch};
use trek_core::staff::digest::Pick;
use trek_core::store::now_ms;

/// The field with what the owner wants done for `on`.
fn at(on: On) -> usize {
    match on {
        On::Error => 0,
        On::Email => 1,
        On::Deadline => 2,
        On::Clash => 3,
    }
}

pub(super) fn title(on: On) -> &'static str {
    match on {
        On::Error => "An error happens too often",
        On::Email => "An email you're waiting for",
        On::Deadline => "Something is due within 48 hours",
        On::Clash => "Two things are at the same time",
    }
}

/// What Trek reads for `on`, under its name.
fn reads(on: On, places: &[&str]) -> String {
    let places = match places {
        [] => "its calendars".to_string(),
        [one] => one.to_string(),
        [most @ .., last] => format!("{} and {last}", most.join(", ")),
    };
    match on {
        On::Error => "Trek counts the open errors of one Sentry project.".into(),
        On::Email => "Every 15 minutes Trek looks in one inbox by itself and reads who wrote, the subject and when. It doesn't open the emails, and changes nothing.".into(),
        On::Deadline => format!("Trek reads {places}."),
        On::Clash => format!("Trek reads the next 7 days in {places}."),
    }
}

/// Which emails count, as the end of "Starts on an email…".
fn which(rule: Rule) -> &'static str {
    match rule {
        Rule::Named => "from someone or about something I name",
        Rule::Bill => "that looks like a bill",
        Rule::Invitation => "that looks like an invitation",
        Rule::Recruiter => "that looks like a recruiter's",
    }
}

/// A row of small controls that reads as a sentence.
fn word(words: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .text_size(px(text::LABEL))
        .text_color(cx.theme().muted_foreground)
        .child(words.into())
}

impl BotsView {
    /// The fields say what's saved for `bot`.
    pub(super) fn events_fill(&self, bot: &Bot, window: &mut Window, cx: &mut Context<Self>) {
        let events = self.workspace.read(cx).bot_events(&bot.id);
        for on in On::ALL {
            let said = events.watch(on).asked(on);
            self.fields.events[at(on)].set(&said, window, cx);
        }
        self.event_names_fill(&events.watch(On::Email), window, cx);
    }

    fn event_names_fill(&self, w: &Watch, window: &mut Window, cx: &mut Context<Self>) {
        self.fields.people.set(&w.people.join(", "), window, cx);
        self.fields.about.set(&w.about.join(", "), window, cx);
    }

    /// The switches, after the bot's access: what's there depends on what it was given.
    pub(super) fn events_section(&self, bot: &Bot, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = cx.theme().clone();
        let ws = self.workspace.read(cx);
        let offered = ws.bot_events_offered(&bot.id);
        if offered.is_empty() {
            return vec![];
        }
        let events = ws.bot_events(&bot.id);
        let at_work = ws.events_at_work(&bot.id);
        let halted = ws.events_held(&bot.id);
        let any = offered.iter().any(|on| events.watch(*on).on);
        let rows: Vec<AnyElement> = (offered.iter().enumerate())
            .map(|(i, on)| self.event_row(bot, i, *on, events.watch(*on), cx))
            .collect();
        let mut out = vec![
            section("Starts by itself", cx),
            caption(
                format!(
                    "When one of these happens, {} starts a thread of its own and does what you wrote here. There it asks you about every edit and command. What happened before you turn one on doesn't count.",
                    bot.name
                ),
                cx,
            ),
            v_flex()
                .id("bot-events")
                .test_support()
                .rounded(px(crate::fluent::surface(radius::CARD)))
                .border_1()
                .border_color(theme.foreground.opacity(0.08))
                .children(rows)
                .into_any_element(),
        ];
        if !any {
            return out;
        }
        let (id, ws) = (bot.id.clone(), self.workspace.downgrade());
        let most = events.most.max(1);
        out.push(
            h_flex()
                .flex_wrap()
                .gap(px(8.))
                .child(word("Starts at most", cx))
                .child(
                    Button::new("bot-events-most")
                        .xsmall()
                        .outline()
                        .label(times(most.into()))
                        .dropdown_caret(true)
                        .dropdown_menu(move |mut menu, _, _| {
                            for n in MOSTS {
                                let (id, ws) = (id.clone(), ws.clone());
                                menu = menu.item(
                                    PopupMenuItem::new(times(n.into()))
                                        .checked(n == most)
                                        .on_click(move |_, _, cx| {
                                            let _ = ws.update(cx, |ws, cx| {
                                                ws.bot_events_most(&id, n, cx);
                                            });
                                        }),
                                );
                            }
                            menu
                        }),
                )
                .child(word("a day, an hour apart.", cx))
                .into_any_element(),
        );
        out.push(caption("What comes in between is one piece of work.", cx));
        if let Some(why) = halted {
            out.push(
                div()
                    .id("bot-events-halted")
                    .test_support()
                    .child(caption(why, cx))
                    .into_any_element(),
            );
        }
        let now = now_ms();
        let next = match (at_work, events.held_until(now)) {
            (true, _) => " The next one waits until that's done.".to_string(),
            (_, Some(at)) => format!(" It can start again {}.", next_words(at)),
            _ => String::new(),
        };
        if let Some(last) = events.started.last().filter(|_| !events.last.is_empty()) {
            out.push(
                div()
                    .id("bot-events-last")
                    .test_support()
                    .child(caption(
                        format!("Last: {}. {}.{next}", next_words(*last), events.last),
                        cx,
                    ))
                    .into_any_element(),
            );
        }
        out
    }

    fn event_row(
        &self,
        bot: &Bot,
        i: usize,
        on: On,
        w: Watch,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        let places = self.workspace.read(cx).event_places(&bot.id, on);
        let bid = bot.id.clone();
        v_flex()
            .id(("bot-event", at(on)))
            .test_support()
            .gap(px(8.))
            .px(px(12.))
            .py(px(8.))
            .when(i > 0, |el| {
                el.border_t_1().border_color(theme.foreground.opacity(0.06))
            })
            .child(control_row(
                title(on),
                reads(on, &places),
                Switch::new(("bot-event-on", at(on)))
                    .checked(w.on)
                    .small()
                    .on_click(cx.listener(move |this, to: &bool, _, cx| {
                        let to = *to;
                        this.workspace
                            .update(cx, |ws, cx| ws.bot_event_switch(&bid, on, to, cx));
                    }))
                    .into_any_element(),
                cx,
            ))
            .when(w.on, |el| {
                el.children(match on {
                    On::Error => Some(self.event_error(bot, &w, cx)),
                    On::Email => Some(self.event_email(bot, &w, cx)),
                    _ => None,
                })
                .child(self.event_ask(bot, on, &w, cx))
            })
            // Off, it says why, when Trek turned it off.
            .when_some(w.failed.clone(), |el, why| {
                el.child(
                    div()
                        .id(("bot-event-failed", at(on)))
                        .test_support()
                        .text_size(px(text::LABEL))
                        .text_color(crate::palette::failed(cx))
                        .child(why),
                )
            })
            .into_any_element()
    }

    /// What the owner wants done.
    fn event_ask(&self, bot: &Bot, on: On, w: &Watch, cx: &mut Context<Self>) -> AnyElement {
        let field: &Field = &self.fields.events[at(on)];
        let typed = field.value(cx).trim().to_string();
        let bid = bot.id.clone();
        v_flex()
            .id(("bot-event-ask", at(on)))
            .test_support()
            .gap(px(6.))
            .child(word(format!("Then {} does this:", bot.name), cx))
            .child(field.view("What the bot does"))
            .when(typed != w.asked(on), |el| {
                el.child(
                    h_flex().child(
                        Button::new(("bot-event-save", at(on)))
                            .xsmall()
                            .outline()
                            .label("Save")
                            .on_click(cx.listener(move |this, _, window, cx| {
                                let typed = this.fields.events[at(on)].value(cx);
                                this.workspace
                                    .update(cx, |ws, cx| ws.bot_event_ask(&bid, on, &typed, cx));
                                // Left empty, it's the usual again.
                                let said = this.workspace.read(cx).bot_events(&bid);
                                let said = said.watch(on).asked(on);
                                this.fields.events[at(on)].set(&said, window, cx);
                                cx.notify();
                            })),
                    ),
                )
            })
            .into_any_element()
    }

    /// Which project's errors, and how many times is too often.
    fn event_error(&self, bot: &Bot, w: &Watch, cx: &mut Context<Self>) -> AnyElement {
        let options = self
            .workspace
            .read(cx)
            .bot_events_projects(&bot.id)
            .cloned();
        let (id, ws) = (bot.id.clone(), self.workspace.downgrade());
        let over = w.over();
        let failed = match &options {
            Some(Options::Failed(why)) => Some(format!("Your projects couldn't be listed: {why}")),
            _ => None,
        };
        v_flex()
            .gap(px(6.))
            .child(
                h_flex()
                    .flex_wrap()
                    .gap(px(8.))
                    .child(word("An error in", cx))
                    .child(self.event_project(bot, w.pick.clone(), options, cx))
                    .child(word("has happened more than", cx))
                    .child(
                        Button::new("bot-event-over")
                            .xsmall()
                            .outline()
                            .label(over.to_string())
                            .dropdown_caret(true)
                            .dropdown_menu(move |mut menu, _, _| {
                                for n in OVERS {
                                    let (id, ws) = (id.clone(), ws.clone());
                                    menu = menu.item(
                                        PopupMenuItem::new(n.to_string())
                                            .checked(n == over)
                                            .on_click(move |_, _, cx| {
                                                let _ = ws.update(cx, |ws, cx| {
                                                    ws.bot_event_over(&id, n, cx);
                                                });
                                            }),
                                    );
                                }
                                menu
                            }),
                    )
                    .child(word("times.", cx)),
            )
            .when_some(failed, |el, why| {
                el.child(
                    div()
                        .text_size(px(text::LABEL))
                        .text_color(crate::palette::failed(cx))
                        .child(why),
                )
            })
            .into_any_element()
    }

    fn event_project(
        &self,
        bot: &Bot,
        now: Option<Pick>,
        options: Option<Options>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let listed: Vec<Pick> = match &options {
            Some(Options::Listed(l)) => l.clone(),
            _ => vec![],
        };
        let label = match (&now, &options) {
            (Some(p), _) => one_line(&p.label, 40),
            (None, Some(Options::Listing)) => "Looking…".into(),
            (None, Some(Options::Listed(l))) if l.is_empty() => "No project found".into(),
            (None, _) => "Choose the project".into(),
        };
        let button = Button::new("bot-event-project")
            .xsmall()
            .outline()
            .label(label);
        let bid = bot.id.clone();
        // Listed again when there's nothing to choose from: after a relaunch, or a failure.
        if listed.is_empty() {
            return button
                .disabled(matches!(options, Some(Options::Listing)))
                .tooltip("Look for your projects")
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.workspace
                        .update(cx, |ws, cx| ws.bot_events_list(&bid, cx));
                }))
                .into_any_element();
        }
        let ws = self.workspace.downgrade();
        let several = listed.iter().any(|p| p.connection != listed[0].connection);
        button
            .dropdown_caret(true)
            .dropdown_menu(move |mut menu, _, _| {
                for p in &listed {
                    let (ws, id, pick) = (ws.clone(), bid.clone(), p.clone());
                    let name = match several {
                        true => format!("{} ({})", p.label, p.connection),
                        false => p.label.clone(),
                    };
                    menu = menu.item(
                        PopupMenuItem::new(name)
                            .checked(now.as_ref() == Some(p))
                            .on_click(move |_, _, cx| {
                                let _ = ws.update(cx, |ws, cx| {
                                    ws.bot_event_pick(&id, pick.clone(), cx);
                                });
                            }),
                    );
                }
                let (ws, id) = (ws.clone(), bid.clone());
                menu.separator()
                    .item(PopupMenuItem::new("Look again").on_click(move |_, _, cx| {
                        let _ = ws.update(cx, |ws, cx| ws.bot_events_list(&id, cx));
                    }))
                    .scrollable(true)
                    .max_h(px(320.))
            })
            .into_any_element()
    }

    /// Which inbox, and which emails in it.
    fn event_email(&self, bot: &Bot, w: &Watch, cx: &mut Context<Self>) -> AnyElement {
        let now = w.rule;
        let rules = self.workspace.read(cx).bot_event_rules(&bot.id);
        let (id, me) = (bot.id.clone(), cx.entity().downgrade());
        v_flex()
            .gap(px(8.))
            .child(self.event_mailbox(bot, w, cx))
            .child(
                h_flex()
                    .flex_wrap()
                    .gap(px(8.))
                    .child(word("An email", cx))
                    .child(
                        Button::new("bot-event-rule")
                            .xsmall()
                            .outline()
                            .label(which(now))
                            .dropdown_caret(true)
                            .dropdown_menu(move |mut menu, _, _| {
                                for rule in rules.clone() {
                                    let (me, id) = (me.clone(), id.clone());
                                    menu = menu.item(
                                        PopupMenuItem::new(which(rule))
                                            .checked(rule == now)
                                            .on_click(move |_, window, cx| {
                                                let _ = me.update(cx, |this, cx| {
                                                    this.event_rule(&id, rule, window, cx);
                                                });
                                            }),
                                    );
                                }
                                menu
                            }),
                    ),
            )
            .when(now == Rule::Named, |el| {
                el.child(self.event_names(bot, w, cx))
            })
            .into_any_element()
    }

    /// Another rule for which emails count. What the bot does goes with it, unless the owner wrote
    /// that themselves.
    fn event_rule(&mut self, id: &str, rule: Rule, window: &mut Window, cx: &mut Context<Self>) {
        let field = &self.fields.events[at(On::Email)];
        let before = self.workspace.read(cx).bot_events(id).watch(On::Email);
        let untouched = field.value(cx).trim() == before.asked(On::Email);
        self.workspace
            .update(cx, |ws, cx| ws.bot_event_rule(id, rule, cx));
        if untouched {
            let now = self.workspace.read(cx).bot_events(id).watch(On::Email);
            field.set(&now.asked(On::Email), window, cx);
        }
        cx.notify();
    }

    /// Whose emails, or what they're about.
    fn event_names(&self, bot: &Bot, w: &Watch, cx: &mut Context<Self>) -> AnyElement {
        let typed = (
            events::names(&self.fields.people.value(cx)),
            events::names(&self.fields.about.value(cx)),
        );
        let changed = typed != (w.people.clone(), w.about.clone());
        let bid = bot.id.clone();
        v_flex()
            .id("bot-event-names")
            .test_support()
            .gap(px(8.))
            .children(self.event_name_rows(cx))
            .when(changed, |el| {
                el.child(
                    h_flex().child(
                        Button::new("bot-event-names-save")
                            .xsmall()
                            .outline()
                            .label("Save")
                            .on_click(cx.listener(move |this, _, window, cx| {
                                let people = this.fields.people.value(cx);
                                let about = this.fields.about.value(cx);
                                this.workspace.update(cx, |ws, cx| {
                                    ws.bot_event_names(&bid, &people, &about, cx);
                                });
                                let now = this.workspace.read(cx).bot_events(&bid);
                                this.event_names_fill(&now.watch(On::Email), window, cx);
                                cx.notify();
                            })),
                    ),
                )
            })
            .when(!changed && w.unnamed(), |el| {
                el.child(word(
                    "Fill in one of them, and the bot starts on those.",
                    cx,
                ))
            })
            .into_any_element()
    }

    /// The two fields, here and in New bot.
    pub(super) fn event_name_rows(&self, cx: &App) -> [AnyElement; 2] {
        [
            ("From", "event-people", &self.fields.people),
            ("Or about", "event-about", &self.fields.about),
        ]
        .map(|(label, id, field)| {
            h_flex()
                .gap(px(8.))
                .child(word(label, cx).w(px(58.)).flex_none())
                .child(
                    div()
                        .id(id)
                        .test_support()
                        .flex_1()
                        .min_w_0()
                        .child(field.view(label)),
                )
                .into_any_element()
        })
    }

    /// Which inbox: named, always.
    fn event_mailbox(&self, bot: &Bot, w: &Watch, cx: &mut Context<Self>) -> AnyElement {
        let ws = self.workspace.read(cx);
        let boxes: Vec<(String, String)> = (ws.bot_mailboxes(&bot.id).into_iter())
            .map(|m| (m.clone(), mailbox_name(ws, &m)))
            .collect();
        let now = w.mailbox.clone();
        let label = (boxes.iter())
            .find(|(m, _)| Some(m) == now.as_ref())
            .map_or("Choose the inbox".to_string(), |(_, shown)| {
                one_line(shown, 48)
            });
        let (id, ws) = (bot.id.clone(), self.workspace.downgrade());
        h_flex()
            .flex_wrap()
            .gap(px(8.))
            .child(word("The inbox of", cx))
            .child(
                Button::new("bot-event-mailbox")
                    .xsmall()
                    .outline()
                    .label(label)
                    .dropdown_caret(true)
                    .dropdown_menu(move |mut menu, _, _| {
                        for (m, shown) in &boxes {
                            let (ws, id, m) = (ws.clone(), id.clone(), m.clone());
                            menu = menu.item(
                                PopupMenuItem::new(shown.clone())
                                    .checked(Some(&m) == now.as_ref())
                                    .on_click(move |_, _, cx| {
                                        let _ = ws.update(cx, |ws, cx| {
                                            ws.bot_event_mailbox(&id, &m, cx);
                                        });
                                    }),
                            );
                        }
                        menu
                    }),
            )
            .into_any_element()
    }
}

fn times(n: u32) -> String {
    match n {
        1 => "once".into(),
        2 => "twice".into(),
        n => format!("{n} times"),
    }
}

/// The account of connection `mailbox`, else what the owner called it.
fn mailbox_name(ws: &Workspace, mailbox: &str) -> String {
    (ws.settings.tools.mcp_servers.iter())
        .find(|s| s.name == mailbox)
        .map(|s| s.signed_in_as.clone())
        .filter(|a| !a.is_empty())
        .unwrap_or_else(|| mailbox.to_string())
}

#[cfg(test)]
mod tests {
    use super::{On, reads};

    #[test]
    fn what_is_read_is_said_in_plain_words() {
        let places = ["its calendar feeds", "Apple's Calendar", "Reminders"];
        assert_eq!(
            reads(On::Deadline, &places),
            "Trek reads its calendar feeds, Apple's Calendar and Reminders."
        );
        // The inbox: how often, and what.
        let inbox = reads(On::Email, &[]);
        let every = format!("{} minutes", trek_core::bots::events::EVERY_MS / 60_000);
        for said in [every.as_str(), "by itself", "who wrote", "the subject"] {
            assert!(inbox.contains(said), "{said}");
        }
    }
}
