//! A page for a family with one sign-in an account (Google): which apps to sign in to, as Trek or
//! as a client of the user's own, then one Sign in. It has a sheet of its own from Settings ›
//! Connections, and is the page of each of its apps in the integrations sheet.

use super::marketplace;
use super::mcp_groups::own_client;
use crate::scale::text;
use crate::ui;
use crate::workspace::{Route, SettingsPage, Workspace};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Sizable as _, StyledExt as _, WindowExt as _, h_flex,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::collections::HashSet;
use trek_core::mcp_accounts::{self, AppState, Family, short_name};
use trek_core::mcp_catalog::{self, ClientSetup, Entry};
use trek_i18n::t;

const WIDTH: f32 = 520.;

/// The steps that make a client for `setup`, and what else an account may need: the texts of
/// `ClientSetup::steps` and `otherwise`.
pub(super) fn client_words(setup: &'static ClientSetup) -> (Vec<String>, String) {
    if std::ptr::eq(setup, &mcp_catalog::GOOGLE_CLOUD) {
        return (
            vec![
                t!("mcp-cloud-step-client"),
                t!("mcp-cloud-step-api"),
                t!("mcp-google-step-copy"),
            ],
            t!("mcp-cloud-otherwise"),
        );
    }
    if std::ptr::eq(setup, &mcp_catalog::GOOGLE_SEARCH) {
        return (
            vec![
                t!("mcp-search-step-client"),
                t!("mcp-search-step-api"),
                t!("mcp-search-step-copy"),
            ],
            t!("mcp-search-otherwise"),
        );
    }
    (
        vec![
            t!("mcp-google-step-setup"),
            t!("mcp-google-step-name"),
            t!("mcp-google-step-copy"),
        ],
        t!("mcp-google-otherwise"),
    )
}

/// An app to tick, with its logo.
pub(super) fn app_tick(
    id: SharedString,
    entry: &'static Entry,
    on: bool,
    cx: &App,
) -> impl StatefulInteractiveElement + IntoElement + use<> {
    ui::check_row(id, "", on, false, cx)
        .test_support()
        .role(Role::CheckBox)
        .aria_label(short_name(entry))
        .aria_toggled(match on {
            true => gpui_kit::accesskit::Toggled::True,
            false => gpui_kit::accesskit::Toggled::False,
        })
        .child(marketplace::logo_shaded(entry, 18., !on, cx))
        .child(short_name(entry))
}

/// Trek, or the user's own client.
pub(super) fn sign_in_as(
    id: &'static str,
    own: bool,
    on_pick: impl Fn(bool, &mut Window, &mut App) + Clone + 'static,
    cx: &App,
) -> AnyElement {
    ui::segmented(
        id,
        vec![(false, "Trek".to_string()), (true, t!("mcp-own-client"))],
        own,
        on_pick,
        cx,
    )
}

pub struct FamilyPage {
    workspace: Entity<Workspace>,
    family: Family,
    /// The app it was opened for, from the integrations sheet.
    entry: Option<&'static Entry>,
    ticked: HashSet<&'static str>,
    /// The fields for a client of the user's own show.
    client_open: bool,
    client_id: Entity<InputState>,
    client_secret: Entity<InputState>,
    _subscriptions: Vec<Subscription>,
}

/// Open `family`'s page in a sheet of its own; `client`: on the user's own client's fields.
pub(super) fn open(
    workspace: Entity<Workspace>,
    family: Family,
    client: bool,
    window: &mut Window,
    cx: &mut App,
) {
    let page = cx.new(|cx| {
        let mut page = FamilyPage::new(workspace, family, None, window, cx);
        page.client_open |= client;
        page
    });
    window.open_dialog(cx, move |dialog, _, _| {
        dialog
            .w(px(WIDTH))
            .p(px(crate::scale::space::XL))
            .child(page.clone())
    });
}

impl FamilyPage {
    pub(super) fn new(
        workspace: Entity<Workspace>,
        family: Family,
        entry: Option<&'static Entry>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let name = family.name();
        let client_id = cx.new(|cx| {
            InputState::new(window, cx).placeholder(match family {
                Family::Google => t!("mcp-client-id"),
                _ => t!("mcp-client-id-of", name = name),
            })
        });
        let client_secret = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(t!("managers-field-client-secret"))
                .masked(true)
        });
        // What's kept, to change; its secret stays as it is unless another is typed.
        let ws = workspace.read(cx);
        let saved = (family.setup())
            .and_then(|s| ws.settings.tools.oauth_client(s.vendor))
            .map(str::to_string);
        if let Some(id) = saved {
            client_id.update(cx, |s, cx| s.set_value(id, window, cx));
            client_secret.update(cx, |s, cx| {
                s.set_placeholder(t!("mcp-client-secret-kept"), window, cx)
            });
        }
        let client_open = !workspace.read(cx).can_sign_in_to(family);
        let subs = vec![
            cx.observe(&workspace, |_, _, cx| cx.notify()),
            cx.subscribe(&client_id, |_, _, _: &InputEvent, cx| cx.notify()),
        ];
        Self {
            workspace,
            family,
            entry,
            ticked: family.apps().iter().map(|e| e.id).collect(),
            client_open,
            client_id,
            client_secret,
            _subscriptions: subs,
        }
    }

    /// The fields that take a sign-in's keys, for whoever binds keys around them.
    pub(super) fn in_field(&self, window: &Window, cx: &App) -> bool {
        [&self.client_id, &self.client_secret]
            .into_iter()
            .any(|i| i.read(cx).focus_handle(cx).is_focused(window))
    }

    fn apps(&self) -> Vec<&'static Entry> {
        (self.family.apps().into_iter())
            .filter(|e| self.ticked.contains(e.id))
            .collect()
    }

    /// To Connections, where the sign-in's line is.
    fn leave(&self, window: &mut Window, cx: &mut Context<Self>) {
        window.close_dialog(cx);
        self.workspace.update(cx, |ws, cx| {
            ws.navigate(Route::Settings(SettingsPage::Connections), cx)
        });
    }

    /// Sign in to a new account, for what's ticked.
    pub(super) fn sign_in(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (family, apps) = (self.family, self.apps());
        if apps.is_empty() || !self.workspace.read(cx).can_sign_in_to(family) {
            return;
        }
        self.workspace
            .update(cx, |ws, cx| ws.add_connected_account(family, &apps, cx));
        self.leave(window, cx);
    }

    fn save_client(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let id = self.client_id.read(cx).value().trim().to_string();
        let secret = self.client_secret.read(cx).value().trim().to_string();
        if id.is_empty() {
            return;
        }
        let family = self.family;
        // The first account follows at once; with accounts here, Add account is.
        let ws = self.workspace.read(cx);
        let first = mcp_accounts::group(&ws.settings.tools.mcp_servers, family)
            .accounts
            .is_empty();
        let apps = if first { self.apps() } else { vec![] };
        self.workspace.update(cx, |ws, cx| {
            ws.use_own_client(family, &id, &secret, apps, cx)
        });
        self.client_open = false;
        self.leave(window, cx);
    }

    /// Forget the saved client: accounts signed in with it keep their sign-ins.
    fn forget(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(setup) = self.family.setup() {
            (self.workspace).update(cx, |ws, cx| ws.forget_oauth_client(setup.vendor, cx));
        }
        self.client_id
            .update(cx, |s, cx| s.set_value("", window, cx));
        self.client_secret.update(cx, |s, cx| {
            s.set_value("", window, cx);
            s.set_placeholder(t!("managers-field-client-secret"), window, cx);
        });
        self.client_open = !self.workspace.read(cx).can_sign_in_to(self.family);
        cx.notify();
    }

    /// The steps that make a client, and its ID and secret to paste.
    fn client_form(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let setup = self.family.setup()?;
        let muted = cx.theme().muted_foreground;
        let line = |s: String| {
            div()
                .text_size(px(text::BODY))
                .line_height(relative(1.5))
                .child(s)
        };
        let (steps, otherwise) = client_words(setup);
        let steps = steps.into_iter().enumerate().map(|(i, step)| {
            h_flex()
                .items_start()
                .gap(px(8.))
                .child(
                    line(format!("{}.", i + 1))
                        .flex_none()
                        .w(px(16.))
                        .text_color(muted),
                )
                .child(line(step).flex_1().min_w_0())
        });
        let console = setup.console;
        let tools = &self.workspace.read(cx).settings.tools;
        let saved = tools.oauth_client(setup.vendor).is_some();
        let back = setup.trek_client().is_some();
        Some(
            v_flex()
                .id("mkt-client")
                .test_support()
                .w_full()
                .gap(px(8.))
                .children(steps)
                .child(
                    h_flex().pt(px(2.)).child(
                        Button::new("mkt-client-console")
                            .outline()
                            .small()
                            .icon(crate::assets::Lucide::SquareArrowOutUpRight)
                            .label(t!("mcp-open-cloud", name = setup.name))
                            .on_click(move |_, _, cx| cx.open_url(console)),
                    ),
                )
                .child(Input::new(&self.client_id).id("mkt-client-id").small())
                .child(
                    Input::new(&self.client_secret)
                        .id("mkt-client-secret")
                        .small()
                        .mask_toggle(),
                )
                .child(line(t!("mcp-own-client-note")).text_color(muted))
                .child(
                    h_flex()
                        .pt(px(4.))
                        .gap_2()
                        .child(
                            Button::new("mkt-client-save")
                                .primary()
                                .small()
                                .label(t!("mcp-use-client"))
                                .disabled(self.client_id.read(cx).value().trim().is_empty())
                                .on_click(
                                    cx.listener(|this, _, window, cx| this.save_client(window, cx)),
                                ),
                        )
                        .when(back, |el| {
                            el.child(
                                Button::new("mkt-client-back")
                                    .ghost()
                                    .small()
                                    .label(t!("connections-cancel"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.client_open = false;
                                        cx.notify();
                                    })),
                            )
                        })
                        .when(saved, |el| {
                            el.child(div().flex_1()).child(
                                Button::new("mkt-client-forget")
                                    .ghost()
                                    .small()
                                    .destructive()
                                    .label(t!("mcp-forget-client"))
                                    .on_click(
                                        cx.listener(|this, _, window, cx| this.forget(window, cx)),
                                    ),
                            )
                        }),
                )
                .child(
                    div()
                        .pt(px(4.))
                        .text_size(px(text::LABEL))
                        .line_height(relative(1.5))
                        .text_color(muted)
                        .child(otherwise),
                )
                .into_any_element(),
        )
    }

    /// The accounts that are here, each with the app the page was opened for: on, or one click
    /// from it.
    fn here(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let ws = self.workspace.read(cx);
        let group = mcp_accounts::group(&ws.settings.tools.mcp_servers, self.family);
        let muted = cx.theme().muted_foreground;
        let entry = self.entry;
        (group.accounts.iter().enumerate())
            .filter(|(_, a)| a.signed_in)
            .map(|(i, a)| {
                let lead = a.lead().to_string();
                let on = (entry.and_then(|e| a.app(e))).is_some_and(|a| a.state == AppState::On);
                h_flex()
                    .w_full()
                    .h(px(40.))
                    .gap(px(12.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(text::BODY))
                            .text_ellipsis()
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .child(a.label()),
                    )
                    .children(entry.map(|entry| {
                        let name = short_name(entry);
                        match on {
                            true => div()
                                .text_size(px(text::BODY))
                                .text_color(muted)
                                .child(t!("mcp-is-on", name = name))
                                .into_any_element(),
                            false => Button::new(SharedString::from(format!("mkt-turn-on-{i}")))
                                .small()
                                .outline()
                                .label(t!("mcp-turn-on", name = name))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.workspace.update(cx, |ws, cx| {
                                        ws.set_account_app(&lead, entry, true, cx)
                                    });
                                    this.leave(window, cx);
                                }))
                                .into_any_element(),
                        }
                    }))
                    .into_any_element()
            })
            .collect()
    }
}

impl Render for FamilyPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let family = self.family;
        let theme = cx.theme().clone();
        let muted = theme.muted_foreground;
        let rule = || div().w_full().h(px(1.)).bg(theme.foreground.opacity(0.07));
        let words = |s: String| {
            #[cfg(any(test, feature = "test-support"))]
            super::shown::text(&s);
            div()
                .text_size(px(text::BODY))
                .line_height(relative(1.5))
                .text_color(muted)
                .child(s)
        };
        #[cfg(any(test, feature = "test-support"))]
        super::shown::text(family.name());
        let ws = self.workspace.read(cx);
        let has_trek = family.setup().is_some_and(|s| s.trek_client().is_some());
        let (own, saved) = own_client(family, ws);
        let here = self.here(cx);
        let page = v_flex()
            .id("mcp-family")
            .test_support()
            .w_full()
            .gap(px(12.))
            .child(
                h_flex()
                    .gap(px(12.))
                    .child(super::SettingsView::family_mark(family, 32., cx))
                    .child(
                        div()
                            .text_size(px(text::HEADING))
                            .font_semibold()
                            .child(family.name()),
                    ),
            );
        if self.client_open {
            return page
                .child(words(match has_trek {
                    true => t!("mcp-make-client", name = family.name()),
                    false => t!("mcp-as-client", name = family.name()),
                }))
                .children(self.client_form(cx));
        }
        let some = !here.is_empty();
        let page = match some {
            true => page.child(v_flex().w_full().children(here)),
            false => {
                let ticks = family.apps().into_iter().map(|entry| {
                    let on = self.ticked.contains(entry.id);
                    h_flex()
                        .w_full()
                        .h(px(34.))
                        .gap(px(12.))
                        .child(
                            div().flex_none().w(px(130.)).child(
                                app_tick(
                                    SharedString::from(format!("mkt-tick-{}", entry.id)),
                                    entry,
                                    on,
                                    cx,
                                )
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        if !this.ticked.remove(entry.id) {
                                            this.ticked.insert(entry.id);
                                        }
                                        cx.notify();
                                    },
                                )),
                            ),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_size(px(text::BODY))
                                .text_color(muted)
                                .text_ellipsis()
                                .whitespace_nowrap()
                                .overflow_hidden()
                                .child(entry.about().shown().into_owned()),
                        )
                });
                let ticks: Vec<_> = ticks.collect();
                page.child(words(t!("mcp-family-note")))
                    .child(v_flex().w_full().children(ticks))
            }
        };
        let choice = has_trek.then(|| {
            let view = cx.entity();
            sign_in_as(
                "mkt-sign-in-as",
                own,
                move |own, _, cx| {
                    view.update(cx, |this, cx| {
                        if own && !saved {
                            this.client_open = true;
                            return cx.notify();
                        }
                        if let Some(setup) = this.family.setup() {
                            this.workspace
                                .update(cx, |ws, cx| ws.pick_oauth_client(setup.vendor, own, cx));
                        }
                    })
                },
                cx,
            )
        });
        let edit = own.then(|| {
            Button::new("mkt-client-edit")
                .small()
                .ghost()
                .label(t!("mcp-edit-client"))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.client_open = true;
                    cx.notify();
                }))
        });
        page.child(rule())
            .child(
                h_flex()
                    .w_full()
                    .gap(px(8.))
                    .when(has_trek, |el| el.child(words(t!("mcp-sign-in-as"))))
                    .children(choice)
                    .children(edit)
                    .child(div().flex_1())
                    .child(
                        Button::new("mkt-detail-add")
                            .small()
                            .map(|b| if some { b.outline() } else { b.primary() })
                            .label(match some {
                                true => t!("mcp-add-account"),
                                false => t!("mcp-sign-in-with", name = family.name()),
                            })
                            .disabled(self.ticked.is_empty())
                            .on_click(cx.listener(|this, _, window, cx| this.sign_in(window, cx))),
                    ),
            )
            .when(own, |el| el.child(words(t!("mcp-own-client-note"))))
    }
}

#[cfg(test)]
mod tests {
    use super::client_words;
    use trek_core::mcp_catalog::{Access, ENTRIES};

    /// An app is told how to make its own client, not another's.
    #[test]
    fn a_clients_words_are_its_setups() {
        for entry in ENTRIES {
            if let Access::OwnClient { setup, .. } = entry.access {
                let (steps, otherwise) = client_words(setup);
                assert_eq!(steps, setup.steps, "{}", entry.id);
                assert_eq!(otherwise, setup.otherwise, "{}", entry.id);
            }
        }
    }
}
