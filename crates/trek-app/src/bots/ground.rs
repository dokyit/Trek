//! What of the owner's day a Trek bot is given, in its settings' Access (`bot-day`): Contacts,
//! Calendar, Reminders, sending texts (Apple's apps, on a Mac) and school, each a switch of its
//! own, off until it's turned on (docs/ground-worker.md). One that's on and that macOS doesn't
//! allow yet says what to do about it.

use super::{BotsView, caption, section};
use crate::scale::{radius, text};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use trek_apple::{Failure, Part, Permission, Permissions};
use trek_core::bots::Bot;
use trek_core::bots::access::{self, Access, Conn};
use trek_core::ground;

/// A school calendar being added in a bot's settings.
pub(super) struct AddFeed {
    /// The fields are open.
    pub open: bool,
    /// It's an assignments calendar rather than classes.
    pub due: bool,
    /// It's being fetched.
    pub busy: bool,
    pub error: Option<String>,
}

impl Default for AddFeed {
    fn default() -> Self {
        AddFeed {
            open: false,
            due: true,
            busy: false,
            error: None,
        }
    }
}

/// What each one does, under its name.
fn what(server: &str) -> &'static str {
    match server {
        ground::CONTACTS => {
            "Finds someone by name, number or email. It can't change your contacts."
        }
        ground::CALENDAR => {
            "Reads the calendars in Apple's Calendar, iCloud included. Each change asks you."
        }
        ground::REMINDERS => "Reads Apple's Reminders. Each change asks you.",
        ground::MESSAGES => {
            "Sends a text from Messages to one person. You see who it goes to and all of it first, every time. It can't read your messages."
        }
        _ => {
            "Reads calendars by their address, a class's or a club's say, and reminds you of what's due. It can't change them."
        }
    }
}

/// What macOS calls `part`, and where the owner turns it on.
fn place(part: Part) -> (&'static str, &'static str) {
    match part {
        Part::Contacts => ("Contacts", "Privacy & Security › Contacts"),
        Part::Calendar => ("Calendar", "Privacy & Security › Calendars"),
        Part::Reminders => ("Reminders", "Privacy & Security › Reminders"),
        Part::Messages => ("Messages", "Privacy & Security › Automation"),
    }
}

/// What a row that's on says of macOS's permission, and the button that goes with it.
#[derive(Debug, PartialEq)]
pub enum Needs {
    /// Allowed, or not known yet.
    Nothing,
    /// macOS hasn't asked: the button has it ask.
    Ask(String),
    /// macOS won't ask again: the button opens System Settings.
    Settings(String),
    /// Nothing the owner can do here.
    Stuck(String),
}

pub fn needs(part: Part, now: Option<&Result<Permissions, Failure>>) -> Needs {
    let (name, page) = place(part);
    let shown = trek_apple::SHOWN;
    let permission = match now {
        None | Some(Err(Failure::NotTrek)) => return Needs::Nothing,
        Some(Err(f)) => return Needs::Stuck(ground::failed(f)),
        Some(Ok(p)) => p.of(part),
    };
    match permission {
        Permission::Allowed => Needs::Nothing,
        Permission::NotAsked | Permission::Unknown => Needs::Ask(match part {
            Part::Messages => {
                format!("macOS asks you once whether “{shown}” may control Messages.")
            }
            _ => format!("macOS asks you once whether “{shown}” may use {name}."),
        }),
        Permission::Denied => Needs::Settings(match part {
            Part::Messages => format!(
                "macOS was told no before and won't ask again. In {page}, turn on Messages under {shown}."
            ),
            Part::Calendar => format!(
                "macOS was told no before and won't ask again. In {page}, give {shown} full access."
            ),
            _ => {
                format!("macOS was told no before and won't ask again. In {page}, turn on {shown}.")
            }
        }),
        Permission::Restricted => Needs::Stuck(format!(
            "This Mac doesn't let any app use {name}: a profile from a school or company stops it."
        )),
    }
}

impl BotsView {
    /// The rows for the owner's day, after the bot's connections.
    pub(super) fn day_section(
        &mut self,
        bot: &Bot,
        a: &Access,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let theme = cx.theme().clone();
        let apple = crate::apple::available();
        if apple {
            self.workspace
                .update(cx, |ws, cx| ws.apple_check(false, cx));
        }
        let allows = self.workspace.read(cx).ground.permissions.clone();
        let unsigned = matches!(allows, Some(Err(Failure::NotTrek)));
        let mut rows: Vec<AnyElement> = vec![];
        for (i, server) in ground::SERVERS.into_iter().enumerate() {
            let part = ground::part(server);
            let on = a.has(Conn::named(server));
            // What can't work here isn't shown, unless it's on and there to be turned off.
            if part.is_some() && (!apple || unsigned) && !on {
                continue;
            }
            let bid = bot.id.clone();
            let mut body = v_flex()
                .flex_1()
                .min_w_0()
                .gap(px(2.))
                .child(
                    div()
                        .text_size(px(text::BODY))
                        .child(access::shown_name(server)),
                )
                .child(
                    div()
                        .text_size(px(text::LABEL))
                        .text_color(theme.muted_foreground)
                        .child(what(server)),
                );
            if let Some(part) = part.filter(|_| on && apple && !unsigned) {
                body = body.children(self.permission_line(i, part, allows.as_ref(), cx));
            }
            if server == ground::CALENDAR && on {
                let others = self.workspace.read(cx).bot_calendar_connections(&bot.id);
                if !others.is_empty() {
                    body = body.child(
                        div()
                            .id("bot-day-routes")
                            .test_support()
                            .text_size(px(text::LABEL))
                            .text_color(theme.muted_foreground)
                            .child(format!(
                                "The accounts it reaches through {} are left out here, so no event is there twice.",
                                others.join(" and ")
                            )),
                    );
                }
            }
            rows.push(
                v_flex()
                    .id(("bot-day-row", i))
                    .test_support()
                    .px(px(12.))
                    .py(px(8.))
                    .gap(px(8.))
                    .when(!rows.is_empty(), |el| {
                        el.border_t_1().border_color(theme.foreground.opacity(0.06))
                    })
                    .child(
                        h_flex().items_start().gap(px(12.)).child(body).child(
                            Switch::new(("bot-day", i))
                                .checked(on)
                                .small()
                                .on_click(cx.listener(move |this, on: &bool, _, cx| {
                                    let on = *on;
                                    this.change_access(&bid, cx, move |a| a.set(server, on));
                                })),
                        ),
                    )
                    .when(server == ground::SCHOOL && on, |el| {
                        el.child(self.school_rows(bot, cx))
                    })
                    .into_any_element(),
            );
        }
        let mut out = vec![
            section("Your day", cx),
            v_flex()
                .id("bot-day-list")
                .test_support()
                .rounded(px(crate::fluent::surface(radius::CARD)))
                .border_1()
                .border_color(theme.foreground.opacity(0.08))
                .children(rows)
                .into_any_element(),
        ];
        if apple && unsigned {
            out.push(
                div()
                    .id("bot-day-unsigned")
                    .test_support()
                    .child(caption(
                        "This copy of Trek isn't signed, so macOS can't let it use Contacts, Calendar, Reminders or Messages. The Trek you download can.",
                        cx,
                    ))
                    .into_any_element(),
            );
        }
        out
    }

    /// What macOS says about a row that's on, where it isn't yes.
    fn permission_line(
        &self,
        i: usize,
        part: Part,
        allows: Option<&Result<Permissions, Failure>>,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let asking = self.workspace.read(cx).ground.asking.contains(&part);
        let (words, button) = match needs(part, allows) {
            Needs::Nothing => return None,
            Needs::Ask(w) => (
                w,
                Some(
                    Button::new(("bot-day-allow", i))
                        .xsmall()
                        .primary()
                        .label(if asking { "Asking…" } else { "Allow" })
                        .disabled(asking)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.workspace.update(cx, |ws, cx| ws.apple_allow(part, cx));
                        })),
                ),
            ),
            Needs::Settings(w) => (
                w,
                Some(
                    Button::new(("bot-day-settings", i))
                        .xsmall()
                        .outline()
                        .label("Open System Settings")
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.workspace
                                .update(cx, |ws, cx| ws.apple_open_settings(part, cx));
                        })),
                ),
            ),
            Needs::Stuck(w) => (w, None),
        };
        Some(
            v_flex()
                .id(("bot-day-needs", i))
                .test_support()
                .pt(px(4.))
                .gap(px(6.))
                .child(div().text_size(px(text::LABEL)).child(words))
                .when_some(button, |el, b| el.child(h_flex().child(b)))
                .into_any_element(),
        )
    }

    /// The calendars a bot reads by their address.
    fn school_rows(&self, bot: &Bot, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let school = self
            .workspace
            .read(cx)
            .bot_school(&bot.id)
            .unwrap_or_default();
        let mut out = v_flex().id("bot-school").test_support().gap(px(8.));
        for (i, f) in school.feeds.iter().enumerate() {
            let problem = self.workspace.read(cx).feed_problem(&f.id);
            let bad = problem.is_some();
            let line = match problem {
                Some(why) => why.to_string(),
                None if f.deadlines => "Things that are due".into(),
                None => "Events".into(),
            };
            let (bid, fid) = (bot.id.clone(), f.id.clone());
            out = out.child(
                h_flex()
                    .id(("bot-feed", i))
                    .test_support()
                    .gap(px(8.))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(div().text_size(px(text::LABEL)).child(f.name.clone()))
                            .child(
                                div()
                                    .text_size(px(text::LABEL))
                                    .text_color(match bad {
                                        true => crate::palette::failed(cx),
                                        false => theme.muted_foreground,
                                    })
                                    .child(line),
                            ),
                    )
                    .child(
                        Button::new(("bot-feed-remove", i))
                            .xsmall()
                            .ghost()
                            .label("Remove")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.workspace
                                    .update(cx, |ws, cx| ws.bot_remove_feed(&bid, &fid, cx));
                            })),
                    ),
            );
        }
        if !school.feeds.is_empty() {
            let bid = bot.id.clone();
            out = out.child(
                h_flex()
                    .gap(px(12.))
                    .child(div().flex_1().min_w_0().text_size(px(text::LABEL)).child(
                        "Remind me a week, two days and the evening before something is due",
                    ))
                    .child(
                        Switch::new("bot-school-remind")
                            .checked(school.remind)
                            .small()
                            .on_click(cx.listener(move |this, on: &bool, _, cx| {
                                let on = *on;
                                this.workspace.update(cx, |ws, cx| {
                                    ws.bot_set_school(&bid, cx, |s| s.remind = on)
                                });
                            })),
                    ),
            );
        }
        if !self.feed.open && !school.feeds.is_empty() {
            return out
                .child(
                    h_flex().child(
                        Button::new("bot-feed-open")
                            .xsmall()
                            .outline()
                            .label("Add another calendar")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.feed = AddFeed {
                                    open: true,
                                    ..Default::default()
                                };
                                cx.notify();
                            })),
                    ),
                )
                .into_any_element();
        }
        let mut kinds = h_flex().flex_wrap().gap(px(6.));
        for (key, due, label) in [
            ("bot-feed-due", true, "Things that are due"),
            ("bot-feed-classes", false, "Events"),
        ] {
            kinds = kinds.child(
                Button::new(key)
                    .xsmall()
                    .map(|b| match self.feed.due == due {
                        true => b.primary(),
                        false => b.outline(),
                    })
                    .label(label)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.feed.due = due;
                        cx.notify();
                    })),
            );
        }
        let bid = bot.id.clone();
        out.child(caption(
            format!("Where the calendar is shown, look for “Calendar feed”, “Subscribe” or “iCal” and copy the address. It stays in {} and the bot never sees it.", crate::words::words().your_credential_store),
            cx,
        ))
        .child(
            div()
                .id("bot-feed-name")
                .test_support()
                .child(Input::new(&self.fields.feed_name).small()),
        )
        .child(
            div()
                .id("bot-feed-address")
                .test_support()
                .child(Input::new(&self.fields.feed_address).small()),
        )
        .child(kinds)
        .when_some(self.feed.error.clone(), |el, e| {
            el.child(
                div()
                    .id("bot-feed-error")
                    .test_support()
                    .text_size(px(text::LABEL))
                    .text_color(crate::palette::failed(cx))
                    .child(e),
            )
        })
        .child(
            h_flex().child(
                Button::new("bot-feed-add")
                    .xsmall()
                    .primary()
                    .label(if self.feed.busy { "Reading…" } else { "Add calendar" })
                    .disabled(self.feed.busy)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.add_feed(&bid, window, cx);
                    })),
            ),
        )
        .into_any_element()
    }

    fn add_feed(&mut self, bot: &str, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.fields.feed_name.read(cx).value().to_string();
        let address = self.fields.feed_address.read(cx).value().to_string();
        self.feed.busy = true;
        self.feed.error = None;
        let due = self.feed.due;
        let (view, window) = (cx.weak_entity(), window.window_handle());
        self.workspace.update(cx, |ws, cx| {
            ws.bot_add_feed(bot, &name, &address, due, cx, move |_, done, cx| {
                // After this change to the workspace: the page reads it as it draws.
                cx.defer(move |cx| {
                    let _ = window.update(cx, |_, window, cx| {
                        let _ = view.update(cx, |this, cx| {
                            this.feed.busy = false;
                            match done {
                                Ok(()) => {
                                    this.feed = AddFeed::default();
                                    for field in [&this.fields.feed_name, &this.fields.feed_address]
                                    {
                                        field.update(cx, |s, cx| {
                                            s.set_value(String::new(), window, cx)
                                        });
                                    }
                                }
                                Err(why) => this.feed.error = Some(why),
                            }
                            cx.notify();
                        });
                    });
                });
            })
        });
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    // By name: all of `super` brings in gpui's own `test`.
    use super::{Needs, Part, Permission, Permissions, needs};

    #[test]
    fn a_row_says_what_to_do_about_macos() {
        let now = |p| Some(Ok(Permissions::all(p)));
        for part in Part::ALL {
            assert_eq!(needs(part, None), Needs::Nothing);
            assert_eq!(
                needs(part, now(Permission::Allowed).as_ref()),
                Needs::Nothing
            );
            for (p, want) in [
                (Permission::NotAsked, "asks you once"),
                (Permission::Unknown, "asks you once"),
                (Permission::Denied, "Privacy & Security"),
                (Permission::Restricted, "school or company"),
            ] {
                let words = match (p, needs(part, now(p).as_ref())) {
                    (Permission::NotAsked | Permission::Unknown, Needs::Ask(w)) => w,
                    (Permission::Denied, Needs::Settings(w)) => w,
                    (Permission::Restricted, Needs::Stuck(w)) => w,
                    (_, other) => panic!("{part:?} {p:?}: {other:?}"),
                };
                assert!(words.contains(want), "{words}");
            }
        }
    }
}
