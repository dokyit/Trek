//! The product digest on the Staff page (its Digest tab): what Trek reads about the owner's
//! product, when, who gets it, and whether it waits for an OK. And the posts the digest's reader
//! drafted, over the requests: the text, Copy, and a button that opens where it goes. Trek posts
//! none of them. The rules are `trek_core::staff::{digest, drafts}`;
//! `crate::workspace::staff_digest` does the work.

use super::{BotsView, avatar, caption, clock, control_row, next_words, one_line, section};
use crate::scale::{radius, text, to_rems};
use crate::workspace::staff_digest::Options;
use crate::workspace::{Route, SettingsPage};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use trek_core::bots::Platform;
use trek_core::bots::schedule::Schedule;
use trek_core::staff::digest::{Pick, Reading, Source};
use trek_core::staff::drafts::Draft;
use trek_i18n::t;

/// The hours a digest can be made at.
const HOURS: std::ops::RangeInclusive<u32> = 5..=22;

/// What's picked in the menu of days.
#[derive(Clone, Copy, PartialEq)]
enum Days {
    All,
    Weekdays,
    Asked,
}

impl Days {
    const ALL: [Days; 3] = [Days::All, Days::Weekdays, Days::Asked];

    fn of(s: Option<Schedule>) -> Days {
        match s {
            Some(Schedule::Weekday { .. }) => Days::Weekdays,
            Some(_) => Days::All,
            None => Days::Asked,
        }
    }

    fn label(self) -> String {
        match self {
            Days::All => t!("bot-digest-every-day"),
            Days::Weekdays => t!("bot-digest-weekdays"),
            Days::Asked => t!("bot-digest-asked"),
        }
    }

    fn at(self, hour: u32) -> Option<Schedule> {
        match self {
            Days::All => Some(Schedule::Day { hour, minute: 0 }),
            Days::Weekdays => Some(Schedule::Weekday { hour, minute: 0 }),
            Days::Asked => None,
        }
    }
}

fn hour_of(s: Option<Schedule>) -> u32 {
    match s {
        Some(Schedule::Day { hour, .. } | Schedule::Weekday { hour, .. }) => hour,
        _ => 8,
    }
}

/// What the button that opens a draft's place says.
fn opens_label(d: &Draft) -> String {
    let place = d.known().map_or(d.place.as_str(), |p| p.name());
    match d.answers() {
        true => t!("bot-post-open", place = place),
        false => t!("bot-place-open", place = place),
    }
}

impl BotsView {
    /// The Digest tab is opened: its one field says what's saved.
    pub(super) fn digest_opened(&self, window: &mut Window, cx: &mut Context<Self>) {
        let vendor = {
            let ws = self.workspace.read(cx);
            ws.staff().digest.reading(Source::AppStore).vendor
        };
        self.fields
            .vendor
            .update(cx, |s, cx| s.set_value(vendor, window, cx));
    }

    pub(super) fn digest_rows(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = cx.theme().clone();
        let ws = self.workspace.read(cx);
        let digest = ws.staff().digest.clone();
        let reader = ws.staff().digest_reader().and_then(|b| ws.bot(b)).cloned();
        let (cant, busy) = (ws.digest_cant(), ws.digest_busy());
        let offered: Vec<Source> = Source::ALL
            .into_iter()
            .filter(|s| !ws.digest_connections(*s).is_empty())
            .collect();
        let who = reader
            .as_ref()
            .map_or_else(|| t!("bot-digest-your-bot"), |b| b.name.clone());
        let mut out = vec![caption(t!("bot-digest-note", who = &who), cx)];

        // What it reads.
        out.push(section(t!("bot-digest-reads"), cx));
        let rows: Vec<AnyElement> = offered
            .iter()
            .enumerate()
            .map(|(i, s)| self.source_row(i, *s, digest.reading(*s), cx))
            .collect();
        if !rows.is_empty() {
            out.push(
                v_flex()
                    .id("digest-sources")
                    .test_support()
                    .rounded(px(crate::fluent::surface(radius::CARD)))
                    .border_1()
                    .border_color(theme.foreground.opacity(0.08))
                    .children(rows)
                    .into_any_element(),
            );
        }
        if offered.len() < Source::ALL.len() {
            out.push(
                h_flex()
                    .flex_wrap()
                    .gap(px(8.))
                    .when(offered.is_empty(), |el| {
                        el.child(caption(t!("bot-digest-connect"), cx))
                    })
                    .child(
                        Button::new("digest-connect")
                            .small()
                            .map(|b| match offered.is_empty() {
                                true => b.outline(),
                                false => b.ghost(),
                            })
                            .label(t!("mcp-add-connection"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.workspace.update(cx, |ws, cx| {
                                    ws.navigate(Route::Settings(SettingsPage::Connections), cx)
                                })
                            })),
                    )
                    .into_any_element(),
            );
        }

        // When, and to whom.
        out.push(section(t!("bot-digest-when"), cx));
        out.push(control_row(
            t!("bot-digest-one"),
            match digest.next(trek_core::store::now_ms()) {
                Some(at) if cant.is_none() => t!("bot-digest-next", when = next_words(at)),
                _ => t!("bot-digest-no-news"),
            },
            self.when_picker(digest.schedule, cx),
            cx,
        ));
        if reader
            .as_ref()
            .is_some_and(|b| b.platform == Platform::GrokBot)
        {
            out.push(control_row(
                t!("bot-digest-unasked"),
                t!("bot-digest-unasked-note", who = &who),
                Switch::new("digest-unasked")
                    .checked(
                        digest.unasked.is_some()
                            && digest.unasked.as_deref() == reader.as_ref().map(|b| &*b.id),
                    )
                    .small()
                    .on_click(cx.listener(|this, on: &bool, _, cx| {
                        let on = *on;
                        this.workspace
                            .update(cx, |ws, cx| ws.digest_unasked(on, cx));
                    }))
                    .into_any_element(),
                cx,
            ));
        }
        let said = match (&cant, busy, &digest.note) {
            (_, true, _) => Some(t!("connections-reading")),
            (Some(why), ..) => Some(why.shown().into_owned()),
            (None, _, Some((at, note))) => Some(t!(
                "bot-digest-said",
                when = clock(*at),
                what = note.shown()
            )),
            _ => None,
        };
        out.push(
            h_flex()
                .flex_wrap()
                .pt(px(8.))
                .gap(px(8.))
                .child(
                    Button::new("digest-make")
                        .small()
                        .outline()
                        .label(t!("bot-digest-make"))
                        .loading(busy)
                        .disabled(cant.is_some() || busy)
                        .on_click(cx.listener(|this, _, _, cx| {
                            let made = this.workspace.update(cx, |ws, cx| ws.digest_make(cx));
                            if let Err(why) = made {
                                this.staff.say(why, true);
                            }
                            cx.notify();
                        })),
                )
                .when(reader.is_none(), |el| {
                    el.child(
                        Button::new("digest-who")
                            .small()
                            .ghost()
                            .label(t!("bot-digest-staff"))
                            .on_click(cx.listener(|this, _, _, cx| this.staff_choose(cx))),
                    )
                })
                .when_some(said, |el, words| {
                    el.child(
                        div()
                            .id("digest-said")
                            .test_support()
                            .flex_1()
                            .min_w(px(180.))
                            .text_size(px(text::LABEL))
                            .text_color(theme.muted_foreground)
                            .child(words),
                    )
                })
                .into_any_element(),
        );
        out
    }

    /// One place it reads: its switch and, on, what's asked about there.
    fn source_row(&self, i: usize, s: Source, r: Reading, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let options = self.workspace.read(cx).digest_options(s).cloned();
        let failed = match &options {
            Some(Options::Failed(why)) => Some(t!("bot-digest-unlisted", why = why.shown())),
            _ => r.failed.as_ref().map(|why| why.shown().into_owned()),
        };
        v_flex()
            .id(("digest-source", i))
            .test_support()
            .gap(px(8.))
            .px(px(12.))
            .py(px(8.))
            .when(i > 0, |el| {
                el.border_t_1().border_color(theme.foreground.opacity(0.06))
            })
            .child(control_row(
                s.name(),
                s.reads().shown().into_owned(),
                Switch::new(("digest-on", i))
                    .checked(r.on)
                    .small()
                    .on_click(cx.listener(move |this, on: &bool, _, cx| {
                        let on = *on;
                        this.workspace
                            .update(cx, |ws, cx| ws.digest_switch(s, on, cx));
                    }))
                    .into_any_element(),
                cx,
            ))
            .when(r.on, |el| {
                el.child(
                    h_flex()
                        .flex_wrap()
                        .gap(px(8.))
                        .child(self.pick_menu(i, s, &r, options, cx))
                        .when(s == Source::AppStore, |el| {
                            el.child(self.vendor_field(&r, cx))
                        }),
                )
                .when_some(failed, |el, why| {
                    el.child(
                        div()
                            .id(("digest-failed", i))
                            .test_support()
                            .text_size(px(text::LABEL))
                            .text_color(crate::palette::failed(cx))
                            .child(why),
                    )
                })
            })
            .into_any_element()
    }

    /// Which of the owner's projects, apps or repositories.
    fn pick_menu(
        &self,
        i: usize,
        s: Source,
        r: &Reading,
        options: Option<Options>,
        cx: &Context<Self>,
    ) -> AnyElement {
        let now = r.pick.clone();
        let listed: Vec<Pick> = match &options {
            Some(Options::Listed(l)) => l.clone(),
            _ => vec![],
        };
        let empty = matches!(&options, Some(Options::Listed(l)) if l.is_empty());
        let label = match (&now, &options) {
            (Some(p), _) => one_line(&p.label, 40),
            (None, Some(Options::Listing)) => t!("bot-looking").into(),
            (None, _) if empty => match s {
                Source::Sentry => t!("bot-event-no-project"),
                Source::AppStore => t!("bot-digest-no-app"),
                Source::GitHub => t!("bot-digest-no-repo"),
            },
            (None, _) => match s {
                Source::Sentry => t!("bot-event-choose-project"),
                Source::AppStore => t!("bot-digest-choose-app"),
                Source::GitHub => t!("bot-digest-choose-repo"),
            },
        };
        // Listed again when there's nothing to choose from: after a relaunch, or a failure.
        if listed.is_empty() {
            return Button::new(("digest-pick", i))
                .small()
                .outline()
                .label(label)
                .disabled(matches!(options, Some(Options::Listing)))
                .tooltip(match s {
                    Source::Sentry => t!("bot-event-look-projects"),
                    Source::AppStore => t!("bot-digest-look-apps"),
                    Source::GitHub => t!("bot-digest-look-repos"),
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.workspace.update(cx, |ws, cx| ws.digest_list(s, cx))
                }))
                .into_any_element();
        }
        let ws = self.workspace.downgrade();
        let several = listed.iter().any(|p| p.connection != listed[0].connection);
        Button::new(("digest-pick", i))
            .small()
            .outline()
            .label(label)
            .dropdown_caret(true)
            .dropdown_menu(move |mut menu, _, _| {
                for p in &listed {
                    let (ws, pick) = (ws.clone(), p.clone());
                    let name = match several {
                        true => format!("{} ({})", p.label, p.connection),
                        false => p.label.clone(),
                    };
                    menu = menu.item(
                        PopupMenuItem::new(name)
                            .checked(now.as_ref() == Some(p))
                            .on_click(move |_, _, cx| {
                                let _ = ws.update(cx, |ws, cx| ws.digest_pick(s, pick.clone(), cx));
                            }),
                    );
                }
                menu.scrollable(true).max_h(px(320.))
            })
            .into_any_element()
    }

    /// The number App Store Connect gives sales reports by.
    fn vendor_field(&self, r: &Reading, cx: &mut Context<Self>) -> AnyElement {
        let typed = self.fields.vendor.read(cx).value().trim().to_string();
        h_flex()
            .id("digest-vendor")
            .test_support()
            .flex_1()
            .min_w(px(230.))
            .gap(px(8.))
            .child(
                div()
                    .flex_none()
                    .text_size(px(text::LABEL))
                    .text_color(cx.theme().muted_foreground)
                    .child(t!("bot-digest-vendor")),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .max_w(px(220.))
                    .child(Input::new(&self.fields.vendor).small()),
            )
            .when(typed != r.vendor, |el| {
                el.child(
                    Button::new("digest-vendor-save")
                        .small()
                        .outline()
                        .label(t!("connections-save"))
                        .on_click(cx.listener(|this, _, window, cx| {
                            let typed = this.fields.vendor.read(cx).value().to_string();
                            this.workspace
                                .update(cx, |ws, cx| ws.digest_vendor(&typed, cx));
                            this.digest_opened(window, cx);
                            cx.notify();
                        })),
                )
            })
            .into_any_element()
    }

    /// The days, and the hour.
    fn when_picker(&self, now: Option<Schedule>, _: &Context<Self>) -> AnyElement {
        let (days, hour) = (Days::of(now), hour_of(now));
        let set = |ws: WeakEntity<crate::workspace::Workspace>, to: Option<Schedule>| {
            move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                let _ = ws.update(cx, |ws, cx| ws.digest_schedule(to, cx));
            }
        };
        let (ws, again) = (self.workspace.downgrade(), self.workspace.downgrade());
        h_flex()
            .flex_none()
            .gap(px(6.))
            .child(
                Button::new("digest-days")
                    .small()
                    .outline()
                    .label(days.label())
                    .dropdown_caret(true)
                    .dropdown_menu(move |mut menu, _, _| {
                        for d in Days::ALL {
                            menu = menu.item(
                                PopupMenuItem::new(d.label())
                                    .checked(d == days)
                                    .on_click(set(ws.clone(), d.at(hour))),
                            );
                        }
                        menu
                    }),
            )
            .when(days != Days::Asked, |el| {
                el.child(
                    Button::new("digest-hour")
                        .small()
                        .outline()
                        .label(format!("{hour:02}:00"))
                        .dropdown_caret(true)
                        .dropdown_menu(move |mut menu, _, _| {
                            for h in HOURS {
                                menu = menu.item(
                                    PopupMenuItem::new(format!("{h:02}:00"))
                                        .checked(h == hour)
                                        .on_click(set(again.clone(), days.at(h))),
                                );
                            }
                            menu.scrollable(true).max_h(px(320.))
                        }),
                )
            })
            .into_any_element()
    }

    // ---------- drafts ----------

    /// The posts waiting for the owner, newest first.
    pub(super) fn post_cards(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let drafts = self.workspace.read(cx).staff().drafts.clone();
        drafts
            .iter()
            .rev()
            .enumerate()
            .map(|(i, d)| self.post_card(i, d, cx))
            .collect()
    }

    fn post_card(&self, i: usize, d: &Draft, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let bot = self.workspace.read(cx).bot(&d.from).cloned();
        let name = bot
            .as_ref()
            .map_or_else(|| t!("bot-someone"), |b| b.name.clone());
        let place = d.known().map_or(d.place.clone(), |p| p.name().to_string());
        let what = match d.answers() {
            true => t!("bot-post-answer", bot = name, place = place),
            false => t!("bot-post-new", bot = name, place = place),
        };
        let copied = self.staff.copied.as_deref() == Some(&d.id);
        let (text, id, gone, opens) = (d.text.clone(), d.id.clone(), d.id.clone(), d.opens());
        v_flex()
            .id(("draft", i))
            .test_support()
            .w_full()
            .px(px(16.))
            .py(px(12.))
            .gap(px(8.))
            .rounded(px(crate::fluent::surface(radius::CARD)))
            .border_1()
            .border_color(crate::palette::needs_you(cx).opacity(0.35))
            .child(
                h_flex()
                    .gap(px(8.))
                    .children(bot.as_ref().map(|b| avatar(b, 24.)))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(text::BODY))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(what),
                    )
                    .child(
                        div()
                            .flex_none()
                            .text_size(to_rems(text::META))
                            .text_color(theme.muted_foreground)
                            .child(clock(d.at)),
                    ),
            )
            .child(
                // As text, whatever is in it.
                div()
                    .id(("draft-text", i))
                    .test_support()
                    .w_full()
                    .px(px(12.))
                    .py(px(8.))
                    .rounded(px(crate::fluent::control(radius::BUTTON)))
                    .bg(theme.foreground.opacity(0.04))
                    .text_size(px(text::BODY))
                    .line_height(relative(1.5))
                    .child(SharedString::from(d.text.clone())),
            )
            // Which post that is, before it's opened.
            .when(d.link.is_some(), |el| {
                el.children(opens.as_ref().map(|to| {
                    div()
                        .id(("draft-link", i))
                        .test_support()
                        .w_full()
                        .truncate()
                        .text_size(to_rems(text::META))
                        .text_color(theme.muted_foreground)
                        .child(to.trim_start_matches("https://").to_string())
                }))
            })
            .child(
                h_flex()
                    .flex_wrap()
                    .justify_end()
                    .gap(px(6.))
                    .child(
                        Button::new(("draft-done", i))
                            .small()
                            .ghost()
                            .label(t!("settings-setup-done"))
                            .tooltip(t!("bot-post-done"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.workspace.update(cx, |ws, cx| {
                                    ws.staff_draft_done(&gone, cx);
                                });
                            })),
                    )
                    .child(
                        Button::new(("draft-copy", i))
                            .small()
                            .outline()
                            .label(if copied {
                                t!("connections-copied")
                            } else {
                                t!("connections-copy")
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
                                this.staff.copied = Some(id.clone());
                                cx.notify();
                            })),
                    )
                    .when_some(opens, |el, to| {
                        el.child(
                            Button::new(("draft-open", i))
                                .small()
                                .outline()
                                .label(opens_label(d))
                                .on_click(move |_, _, cx| cx.open_url(&to)),
                        )
                    }),
            )
            .into_any_element()
    }
}
