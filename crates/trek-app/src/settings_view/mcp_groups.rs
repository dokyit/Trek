//! Settings › Connections, the accounts of an app or a family of them (`trek_core::mcp_accounts`):
//! one block with its name, Add account always at its end, and a line for each account: whose it
//! is, which apps it has, and one switch. An account's Details have each app with its own switch
//! and its tools. A sign-in to a new account has a line of its own while it's under way.

use super::SettingsView;
use super::connections::Tone;
use super::marketplace;
use super::mcp_family;
use crate::scale::{radius, text};
use crate::ui::Tip as _;
use crate::workspace::{McpCheck, McpSignIn, Workspace, open_sign_in_page};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{
    ActiveTheme as _, IconName, Sizable as _, StyledExt as _, h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::collections::HashSet;
use trek_core::mcp_accounts::{Account, App as AccountApp, AppState, Family, Group, short_name};
use trek_core::mcp_catalog::Entry;
use trek_core::settings::McpServerConfig;
use trek_i18n::{Said, said, t};

/// An account's lines begin where the block's name does: past its mark.
const INSET: f32 = 40.;
/// An app's logo in an account's line, and the room between two.
const LOGO: f32 = 18.;

/// What an account's line offers to put right.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Fix {
    Nothing,
    /// Sign the account in (again).
    SignIn(String),
    /// Sign in one connection that keeps its own sign-in (Microsoft's).
    SignInTo(String),
    /// Ask for the apps its sign-in came back without.
    AskAgain(Vec<&'static Entry>),
    /// The browser has it: show the page again, or give it up.
    Wait {
        page: Option<String>,
    },
    /// It failed: try again, or put it away.
    Retry,
}

/// What's said of an account whose apps' boxes were left unticked on the sign-in's page: "Gmail
/// and Slides were left unticked".
fn unticked(names: &[&str]) -> Said {
    let (last, some) = names.split_last().unwrap_or((&"", &[]));
    said!(
        "mcp-unticked",
        count = names.len(),
        some = some.join(", "),
        last = *last
    )
}

/// What has a sign-in start over as the other client: the user's own (`own`) or Trek's.
pub(crate) fn other_client_label(own: bool) -> Said {
    match own {
        true => said!("mcp-use-own-client"),
        false => said!("mcp-use-trek"),
    }
}

/// When that's what to do.
fn other_client_words(family: Family, own: bool) -> String {
    match own {
        true => t!("mcp-blocked-trek", name = family.name()),
        false => t!("mcp-blocked-own", name = family.name()),
    }
}

/// What's said of a sign-in under way, or that failed.
pub(crate) fn sign_in_words(s: &McpSignIn) -> (Tone, Said, Option<Said>, Fix) {
    match s {
        McpSignIn::Starting(_) => (
            Tone::Quiet,
            said!("mcp-opening"),
            None,
            Fix::Wait { page: None },
        ),
        McpSignIn::Waiting { url, .. } => (
            Tone::NeedsYou,
            said!("mcp-waiting-you"),
            None,
            Fix::Wait {
                page: Some(url.clone()),
            },
        ),
        McpSignIn::OnPhone(_) => (
            Tone::NeedsYou,
            said!("mcp-on-phone"),
            None,
            Fix::Wait { page: None },
        ),
        McpSignIn::Code { url, code, .. } => (
            Tone::NeedsYou,
            said!("mcp-code", code = code),
            Some(said!("mcp-code-note")),
            Fix::Wait {
                page: Some(url.clone()),
            },
        ),
        McpSignIn::Failed(why) => (Tone::Bad, why.clone(), None, Fix::Retry),
    }
}

/// What an account's line says under its address: nothing while all's well.
pub(crate) fn account_status(
    family: Family,
    account: &Account,
    servers: &[McpServerConfig],
    check: impl Fn(&str) -> Option<McpCheck>,
    sign_in: Option<&McpSignIn>,
) -> Option<(Tone, Said, Option<Said>, Fix)> {
    if let Some(s) = sign_in {
        return Some(sign_in_words(s));
    }
    let one = family.setup().is_some();
    if one && !account.signed_in {
        return Some((
            Tone::NeedsYou,
            said!("mcp-not-signed-in"),
            Some(said!("mcp-not-signed-in-note")),
            Fix::SignIn(t!("settings-sign-in")),
        ));
    }
    let on = |a: &&AccountApp| a.state == AppState::On;
    let found = |a: &AccountApp| {
        let name = a.lead()?;
        let found = check(name)?;
        Some((a.entry, name.to_string(), found))
    };
    let checks: Vec<_> = account.apps.iter().filter(on).filter_map(found).collect();
    let ended = checks
        .iter()
        .find(|(_, _, c)| matches!(c, McpCheck::NeedsSignIn(_)));
    if let Some((entry, name, _)) = ended {
        let signed_in = (servers.iter()).any(|s| &s.name == name && s.signed_in);
        return Some(match (one, family.has_apps()) {
            (true, _) => (
                Tone::NeedsYou,
                said!("mcp-ended"),
                None,
                Fix::SignIn(t!("settings-accounts-sign-in-again")),
            ),
            (false, true) => (
                Tone::NeedsYou,
                said!("mcp-app-needs-sign-in", app = short_name(entry)),
                None,
                Fix::SignInTo(name.clone()),
            ),
            (false, false) => (
                Tone::NeedsYou,
                match signed_in {
                    true => said!("mcp-ended"),
                    false => said!("mcp-not-signed-in"),
                },
                (!signed_in).then(|| said!("mcp-not-signed-in-note")),
                Fix::SignInTo(name.clone()),
            ),
        });
    }
    let refused: Vec<&'static Entry> = account.refused().map(|a| a.entry).collect();
    if !refused.is_empty() {
        let names: Vec<&str> = refused.iter().map(|e| short_name(e)).collect();
        return Some((
            Tone::NeedsYou,
            unticked(&names),
            None,
            Fix::AskAgain(refused),
        ));
    }
    if let Some((entry, _, McpCheck::Failed(why))) =
        (checks.iter()).find(|(_, _, c)| matches!(c, McpCheck::Failed(_)))
    {
        let words = match family.has_apps() {
            true => Said::from(short_name(entry)).and(": ", why.clone()),
            false => why.clone(),
        };
        return Some((Tone::Bad, words, None, Fix::Nothing));
    }
    if one && account.address.is_empty() {
        return Some((
            Tone::Quiet,
            said!("mcp-sign-in-to-name"),
            None,
            Fix::SignIn(t!("settings-accounts-sign-in-again")),
        ));
    }
    None
}

/// "11 tools", "9 of 11 tools".
pub(crate) fn tools_words(m: &McpServerConfig, tools: &[String]) -> Said {
    let on = tools.iter().filter(|t| m.tool_on(t)).count();
    match (on == tools.len(), tools.len()) {
        (true, n) => said!("mcp-tools", count = n),
        (false, n) => said!("mcp-tools-some", on = on, count = n),
    }
}

impl SettingsView {
    /// A family's mark: Google's G, Microsoft's squares, or the app's own logo.
    pub(super) fn family_mark(family: Family, size: f32, cx: &App) -> AnyElement {
        marketplace::logo_of(family.id(), family.name(), size, cx)
    }

    /// A family with its accounts.
    pub(super) fn mcp_group(&mut self, group: &Group, cx: &mut Context<Self>) -> AnyElement {
        let family = group.family;
        let id = family.id();
        let ws = self.workspace.read(cx);
        let new = ws.new_account_sign_ins(family);
        let finding = family.setup().is_some() && ws.finding_accounts();
        // Those nobody knows the address of yet are one line while Trek finds out.
        let shown: Vec<(usize, Account)> = (group.accounts.iter().cloned().enumerate())
            .filter(|(_, a)| !(finding && a.signed_in && a.address.is_empty()))
            .collect();
        let muted = cx.theme().muted_foreground;
        let line = cx.theme().foreground.opacity(0.07);
        let counted = match (finding, shown.len()) {
            (true, _) | (false, 0 | 1) => None,
            (false, n) => Some(t!("mcp-accounts", count = n)),
        };
        #[cfg(any(test, feature = "test-support"))]
        {
            super::shown::text(family.name());
            counted.iter().for_each(|c| super::shown::text(c));
        }
        let head = h_flex()
            .w_full()
            .min_h(px(56.))
            .gap(px(12.))
            .child(Self::family_mark(family, 28., cx))
            .child(
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(8.))
                    .child(
                        div()
                            .text_size(px(text::BODY))
                            .font_medium()
                            .child(family.name()),
                    )
                    .children(
                        counted.map(|c| div().text_size(px(text::BODY)).text_color(muted).child(c)),
                    ),
            )
            .child(
                Button::new(SharedString::from(format!("mcp-add-account-{id}")))
                    .small()
                    .outline()
                    .icon(IconName::Plus)
                    .label(t!("mcp-add-account"))
                    .accessibility_label(t!("mcp-add-account-of", name = family.name()))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.add_family_account(family, window, cx)
                    })),
            );
        let mut lines: Vec<AnyElement> = vec![];
        for (i, account) in &shown {
            lines.push(self.account_line(family, *i, account, cx));
        }
        if finding {
            lines.push(
                div()
                    .py(px(12.))
                    .child(Self::status_line(
                        format!("mcp-finding-{id}"),
                        Tone::Quiet,
                        t!("mcp-finding"),
                        None,
                        cx,
                    ))
                    .into_any_element(),
            );
        }
        for (key, ask) in new {
            lines.push(self.new_account_line(&key, &ask.asked, cx));
        }
        if let Some(foot) = self.sign_in_as_line(family, cx) {
            lines.push(foot);
        }
        v_flex()
            .id(SharedString::from(format!("mcp-group-{id}")))
            .test_support()
            .role(Role::Group)
            .aria_label(family.name())
            .w_full()
            .child(head)
            .child(
                v_flex().w_full().pl(px(INSET)).children(
                    (lines.into_iter())
                        .map(|l| div().w_full().border_t_1().border_color(line).child(l)),
                ),
            )
            .into_any_element()
    }

    /// Add account: straight to the browser; without a client to sign in as, its page first.
    fn add_family_account(&mut self, family: Family, window: &mut Window, cx: &mut Context<Self>) {
        match self.workspace.read(cx).can_sign_in_to(family) {
            true => {
                self.workspace
                    .update(cx, |ws, cx| ws.add_connected_account(family, &[], cx));
            }
            false => mcp_family::open(self.workspace.clone(), family, true, window, cx),
        }
    }

    /// One account's line: whose it is, its apps, Details and its switch, with what it needs
    /// beneath its address.
    fn account_line(
        &mut self,
        family: Family,
        i: usize,
        account: &Account,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let ws = self.workspace.read(cx);
        let servers = ws.settings.tools.mcp_servers.clone();
        let sign_in = ws.account_sign_in(account);
        let status = account_status(
            family,
            account,
            &servers,
            |n| ws.mcp_checks.get(n).cloned(),
            sign_in.as_ref().map(|(_, s)| s),
        );
        let key = sign_in.map_or_else(|| account.lead().to_string(), |(k, _)| k);
        let lead = account.lead().to_string();
        let open = (self.mcp_open.as_ref()).is_some_and(|o| account.has(o));
        let id = |what: &str| SharedString::from(format!("mcp-{what}-{}-{i}", family.id()));
        let who = account.label();
        let muted = cx.theme().muted_foreground;
        #[cfg(any(test, feature = "test-support"))]
        super::shown::text(&who);
        let (fix, status) = match status {
            Some((tone, words, detail, fix)) => (
                fix,
                Some(Self::status_line(
                    id("account-status"),
                    tone,
                    words.shown().into_owned(),
                    detail.map(|d| d.shown().into_owned()),
                    cx,
                )),
            ),
            None => (Fix::Nothing, None),
        };
        // Below the address, across the row: beside it, they'd run into the apps on a narrow page.
        let state = status.map(|status| {
            let never = !account.signed_in;
            h_flex()
                .w_full()
                .gap(px(12.))
                .child(div().flex_1().min_w_0().child(status))
                .children(self.fix_buttons(fix, &key, &lead, never, &id("account"), cx))
        });
        let instead = self.other_client_line(family, &key, None, &id("account"), cx);
        let logos = family.has_apps().then(|| {
            h_flex().flex_none().gap(px(6.)).children(
                (account.apps.iter()).map(|app| self.app_mark(family, i, account, app, cx)),
            )
        });
        let line = h_flex()
            .w_full()
            .min_h(px(30.))
            .gap(px(12.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(px(text::BODY))
                    .text_ellipsis()
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .when(account.address.is_empty(), |el| el.text_color(muted))
                    .child(who.clone()),
            )
            .children(logos)
            .child(
                // As wide for "Hide" as for "Details", so nothing moves as it opens.
                h_flex().flex_none().w(px(62.)).justify_center().child(
                    Button::new(id("account-details"))
                        .small()
                        .ghost()
                        .label(if open {
                            t!("connections-hide")
                        } else {
                            t!("connections-details")
                        })
                        .accessibility_label(t!("mcp-details-of", name = &who))
                        .on_click(cx.listener({
                            let lead = lead.clone();
                            move |this, _, window, cx| {
                                this.toggle_account(&lead, window, cx);
                            }
                        })),
                ),
            )
            .child(
                Switch::new(id("account-on"))
                    .checked(account.on())
                    .accessibility_label(t!("mcp-for-agents", name = &who))
                    .on_click(cx.listener({
                        let lead = lead.clone();
                        move |this, v: &bool, _, cx| {
                            let on = *v;
                            this.workspace
                                .update(cx, |ws, cx| ws.set_account_on(&lead, on, cx))
                        }
                    })),
            );
        let row = v_flex()
            .id(id("account"))
            .test_support()
            .role(Role::Group)
            .aria_label(SharedString::from(who.clone()))
            .w_full()
            .py(px(8.))
            .child(line)
            .children(state)
            .children(instead);
        if !open {
            return row.into_any_element();
        }
        let inside = match family.has_apps() {
            true => self.account_apps(family, i, account, &servers, cx),
            false => {
                let at = servers.iter().position(|s| s.name == lead).unwrap_or(0);
                let check = self.workspace.read(cx).mcp_checks.get(&lead).cloned();
                self.mcp_details(at, &servers[at], check.as_ref(), false, cx)
            }
        };
        v_flex()
            .w_full()
            .child(row)
            .child(inside)
            .into_any_element()
    }

    /// Close the details that are open, as one is removed. An edit left half done in them goes
    /// too.
    pub(super) fn close_connection(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.mcp_editing.is_some() {
            self.cancel_mcp_edit(window, cx);
        }
        self.mcp_open = None;
    }

    /// Show or hide the details of the account whose first connection is `lead`.
    fn toggle_account(&mut self, lead: &str, window: &mut Window, cx: &mut Context<Self>) {
        let open = self.workspace.read(cx).account_of(lead);
        let was =
            (self.mcp_open.as_ref()).is_some_and(|o| open.as_ref().is_some_and(|(_, a)| a.has(o)));
        // An edit left half done goes with the details it's in.
        if self.mcp_editing.is_some() {
            self.cancel_mcp_edit(window, cx);
        }
        self.mcp_tools_open = None;
        self.mcp_open = (!was).then(|| lead.to_string());
        cx.notify();
    }

    /// An app's logo in an account's line: lit while it's on. One that's off is a button that
    /// turns it on; one that's on opens the account's details.
    fn app_mark(
        &self,
        family: Family,
        i: usize,
        account: &Account,
        app: &AccountApp,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let entry = app.entry;
        let on = app.state == AppState::On;
        let lead = account.lead().to_string();
        let name = short_name(entry);
        let tip = match on {
            true => name.to_string(),
            false => t!("mcp-turn-on", name = name),
        };
        div()
            .id(SharedString::from(format!(
                "mcp-app-{}-{i}-{}",
                family.id(),
                entry.id
            )))
            .test_support()
            .role(Role::Button)
            .aria_label(SharedString::from(match on {
                true => t!("mcp-is-on", name = name),
                false => tip.clone(),
            }))
            .cursor_pointer()
            .rounded(px(radius::TAG))
            .when(!on, |el| el.opacity(0.28).hover(|el| el.opacity(0.75)))
            .tip(tip)
            .child(marketplace::logo_shaded(entry, LOGO, !on, cx))
            .on_click(cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();
                match on {
                    true => this.toggle_account(&lead, window, cx),
                    false => this
                        .workspace
                        .update(cx, |ws, cx| ws.set_account_app(&lead, entry, true, cx)),
                }
            }))
            .into_any_element()
    }

    /// Under a sign-in that waits on the browser or failed: start it over as the other client,
    /// where there is one. The vendor says no on its own page, so Trek can't know that it did.
    /// `apps`: those ticked to ask for, when they're being picked.
    fn other_client_line(
        &self,
        family: Family,
        key: &str,
        apps: Option<Vec<&'static Entry>>,
        id: &SharedString,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        use gpui_kit::component::Disableable as _;
        let own = self.workspace.read(cx).other_client(key)?;
        let words = other_client_words(family, own);
        #[cfg(any(test, feature = "test-support"))]
        super::shown::text(&words);
        let key = key.to_string();
        Some(
            h_flex()
                .w_full()
                .pt(px(6.))
                .gap_x(px(12.))
                .child(
                    // Under the state's words, past their dot.
                    div()
                        .flex_1()
                        .min_w_0()
                        .pl(px(12.))
                        .text_size(px(text::BODY))
                        .line_height(relative(1.5))
                        .text_color(cx.theme().muted_foreground)
                        .child(words),
                )
                .child(
                    Button::new(SharedString::from(format!("{id}-other-client")))
                        .small()
                        .outline()
                        .flex_none()
                        .label(other_client_label(own).shown().into_owned())
                        .disabled(apps.as_ref().is_some_and(Vec::is_empty))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.mcp_choosing = None;
                            this.workspace.update(cx, |ws, cx| {
                                ws.sign_in_as_other_client(&key, apps.clone(), cx)
                            })
                        })),
                )
                .into_any_element(),
        )
    }

    /// What an account's line offers to put right, as buttons. `never`: it was never signed in
    /// to, so it can go as well.
    fn fix_buttons(
        &self,
        fix: Fix,
        key: &str,
        lead: &str,
        never: bool,
        id: &SharedString,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let button = |what: &str, label: String| {
            Button::new(SharedString::from(format!("{id}-{what}")))
                .small()
                .label(label)
        };
        let (key, lead) = (key.to_string(), lead.to_string());
        let cancel = |cx: &mut Context<Self>| {
            let key = key.clone();
            button("cancel", t!("connections-cancel"))
                .ghost()
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.workspace
                        .update(cx, |ws, cx| ws.cancel_account_sign_in(&key, cx))
                }))
        };
        let remove = never.then(|| {
            let lead = lead.clone();
            button("remove", t!("settings-remove"))
                .destructive()
                .ghost()
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.close_connection(window, cx);
                    this.workspace
                        .update(cx, |ws, cx| ws.remove_connected_account(&lead, cx))
                }))
        });
        let row = h_flex().flex_none().gap_1();
        Some(match fix {
            Fix::Nothing => return None,
            Fix::SignIn(label) => row
                .child(button("sign-in", label).outline().on_click(cx.listener(
                    move |this, _, _, cx| {
                        this.workspace
                            .update(cx, |ws, cx| ws.sign_in_connected_account(&lead, &[], cx))
                    },
                )))
                .children(remove)
                .into_any_element(),
            Fix::SignInTo(name) => row
                .child(
                    button("sign-in", t!("settings-sign-in"))
                        .outline()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.workspace
                                .update(cx, |ws, cx| ws.sign_in_mcp_server(&name, cx))
                        })),
                )
                .children(remove)
                .into_any_element(),
            Fix::AskAgain(apps) => row
                .child(
                    button("ask-again", t!("composer-ask-again"))
                        .outline()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.workspace
                                .update(cx, |ws, cx| ws.sign_in_connected_account(&lead, &apps, cx))
                        })),
                )
                .into_any_element(),
            Fix::Wait { page } => row
                .children(page.map(|url| {
                    button("again", t!("mcp-open-again"))
                        .outline()
                        .on_click(move |_, _, cx| open_sign_in_page(&url, cx))
                }))
                .child(cancel(cx))
                .into_any_element(),
            Fix::Retry => row
                .child(
                    button("retry", t!("connections-try-again"))
                        .outline()
                        .on_click({
                            let key = key.clone();
                            cx.listener(move |this, _, _, cx| {
                                this.workspace
                                    .update(cx, |ws, cx| ws.retry_account_sign_in(&key, None, cx))
                            })
                        }),
                )
                .child(cancel(cx))
                .into_any_element(),
        })
    }

    /// The line of a sign-in to a new account: where it stands; and, where Google turned it away
    /// or its page leads nowhere, which apps to ask for.
    fn new_account_line(
        &mut self,
        key: &str,
        asked: &[&'static Entry],
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(sign_in) = self.workspace.read(cx).mcp_sign_ins.get(key).cloned() else {
            return div().into_any_element();
        };
        let failed = matches!(sign_in, McpSignIn::Failed(_));
        let choosing = failed || (self.mcp_choosing.as_ref()).is_some_and(|(k, _)| k == key);
        let (tone, words, detail, fix) = sign_in_words(&sign_in);
        #[cfg(any(test, feature = "test-support"))]
        super::shown::text(&t!("mcp-new-account"));
        let id = SharedString::from(format!("mcp-new-{key}"));
        let at = key.to_string();
        let choose = (!choosing && matches!(sign_in, McpSignIn::Waiting { .. })).then(|| {
            let (at, all) = (
                at.clone(),
                asked.iter().map(|e| e.id).collect::<HashSet<_>>(),
            );
            Button::new(SharedString::from(format!("{id}-choose")))
                .small()
                .ghost()
                .label(t!("mcp-choose-apps"))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.mcp_choosing = Some((at.clone(), all.clone()));
                    cx.notify();
                }))
        });
        let buttons = (!choosing).then(|| {
            h_flex()
                .flex_none()
                .gap_1()
                .children(choose)
                .children(self.fix_buttons(fix, key, "", false, &id, cx))
        });
        // As an account's line: the address's place, then where it stands across the row, with
        // the buttons under it where the page is too narrow for both.
        let head = v_flex()
            .id(id.clone())
            .test_support()
            .w_full()
            .pt(px(8.))
            .child(div().text_size(px(text::BODY)).child(t!("mcp-new-account")))
            .child(
                h_flex()
                    .w_full()
                    .flex_wrap()
                    .justify_end()
                    .gap_x(px(12.))
                    .gap_y(px(4.))
                    .child(div().flex_1().min_w(px(230.)).child(Self::status_line(
                        SharedString::from(format!("{id}-status")),
                        tone,
                        words.shown().into_owned(),
                        detail.map(|d| d.shown().into_owned()),
                        cx,
                    )))
                    .children(buttons),
            );
        let family = Family::of_entry(asked[0]).unwrap_or(Family::Google);
        if !choosing {
            let instead = self.other_client_line(family, key, None, &id, cx);
            return v_flex()
                .w_full()
                .pb(px(8.))
                .child(head)
                .children(instead)
                .into_any_element();
        }
        // Which apps to ask for, then again.
        let ticked: HashSet<&'static str> = match &self.mcp_choosing {
            Some((k, ticked)) if k == key => ticked.clone(),
            _ => asked.iter().map(|e| e.id).collect(),
        };
        let apps: Vec<&'static Entry> = (family.apps().into_iter())
            .filter(|e| ticked.contains(e.id))
            .collect();
        let instead = self.other_client_line(family, key, Some(apps.clone()), &id, cx);
        let none = apps.is_empty();
        let ticks = family.apps().into_iter().map(|entry| {
            let on = ticked.contains(entry.id);
            let (at, ticked) = (at.clone(), ticked.clone());
            h_flex().w(relative(1. / 3.)).py(px(6.)).child(
                mcp_family::app_tick(
                    SharedString::from(format!("{id}-tick-{}", entry.id)),
                    entry,
                    on,
                    cx,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    let mut ticked = ticked.clone();
                    if !ticked.remove(entry.id) {
                        ticked.insert(entry.id);
                    }
                    this.mcp_choosing = Some((at.clone(), ticked));
                    cx.notify();
                })),
            )
        });
        let ticks = h_flex()
            .w_full()
            .flex_wrap()
            .children(ticks.collect::<Vec<_>>());
        v_flex()
            .w_full()
            .pb(px(12.))
            .child(head)
            .children(instead)
            .child(ticks.pt(px(6.)))
            .child(
                h_flex()
                    .pt(px(8.))
                    .gap_1()
                    .child(
                        Button::new(SharedString::from(format!("{id}-go")))
                            .small()
                            .outline()
                            .label(match failed {
                                true => t!("connections-try-again"),
                                false => t!("settings-sign-in"),
                            })
                            .when(none, |b| {
                                use gpui_kit::component::Disableable as _;
                                b.disabled(true)
                            })
                            .on_click(cx.listener({
                                let at = at.clone();
                                move |this, _, _, cx| {
                                    this.mcp_choosing = None;
                                    this.workspace.update(cx, |ws, cx| {
                                        ws.retry_account_sign_in(&at, Some(apps.clone()), cx)
                                    })
                                }
                            })),
                    )
                    .child(
                        Button::new(SharedString::from(format!("{id}-cancel")))
                            .small()
                            .ghost()
                            .label(t!("connections-cancel"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.mcp_choosing = None;
                                this.workspace
                                    .update(cx, |ws, cx| ws.cancel_account_sign_in(&at, cx))
                            })),
                    ),
            )
            .into_any_element()
    }

    /// An opened account: each app with its tools and its switch, then what can be done with the
    /// whole account.
    fn account_apps(
        &mut self,
        family: Family,
        i: usize,
        account: &Account,
        servers: &[McpServerConfig],
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        let lead = account.lead().to_string();
        let checks = self.workspace.read(cx).mcp_checks.clone();
        let mut rows: Vec<AnyElement> = vec![];
        for app in &account.apps {
            let entry = app.entry;
            let name = short_name(entry);
            let id = |what: &str| {
                SharedString::from(format!("mcp-{what}-{}-{i}-{}", family.id(), entry.id))
            };
            let server = app.lead().and_then(|c| {
                let at = servers.iter().position(|s| s.name == c)?;
                Some((at, &servers[at]))
            });
            let check = app.lead().and_then(|c| checks.get(c));
            let showing = app.lead().is_some() && self.mcp_tools_open.as_deref() == app.lead();
            let on = app.state == AppState::On;
            let end = match (&app.state, check, server) {
                (AppState::Refused, _, _) => Some(
                    h_flex()
                        .gap_1()
                        .child(
                            div()
                                .text_size(px(text::BODY))
                                .text_color(muted)
                                .child(t!("mcp-unticked-app")),
                        )
                        .child(
                            Button::new(id("app-leave"))
                                .small()
                                .ghost()
                                .label(t!("mcp-leave-off"))
                                .on_click(cx.listener({
                                    let lead = lead.clone();
                                    move |this, _, _, cx| {
                                        this.workspace
                                            .update(cx, |ws, cx| ws.leave_app_off(&lead, entry, cx))
                                    }
                                })),
                        )
                        .into_any_element(),
                ),
                (AppState::On, Some(McpCheck::Works(tools)), Some((_, m))) => Some(
                    Button::new(id("app-tools"))
                        .small()
                        .ghost()
                        .label(tools_words(m, tools).shown().into_owned())
                        .accessibility_label(t!("mcp-tools-of", name = name))
                        .on_click(cx.listener({
                            let c = m.name.clone();
                            move |this, _, _, cx| {
                                let was = this.mcp_tools_open.as_deref() == Some(c.as_str());
                                this.mcp_tools_open = (!was).then(|| c.clone());
                                cx.notify();
                            }
                        }))
                        .into_any_element(),
                ),
                (AppState::On, Some(McpCheck::Checking(_)), _) => Some(
                    div()
                        .pr(px(8.))
                        .text_size(px(text::BODY))
                        .text_color(muted)
                        .child(t!("connections-checking"))
                        .into_any_element(),
                ),
                _ => None,
            };
            #[cfg(any(test, feature = "test-support"))]
            super::shown::text(name);
            rows.push(
                h_flex()
                    .id(id("app-row"))
                    .test_support()
                    .w_full()
                    .h(px(36.))
                    .gap(px(8.))
                    .child(marketplace::logo(entry, LOGO, cx))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(text::BODY))
                            .child(name),
                    )
                    .children(end)
                    .child(
                        Switch::new(id("app-on"))
                            .checked(on)
                            .accessibility_label(t!("mcp-for-agents", name = name))
                            .on_click(cx.listener({
                                let lead = lead.clone();
                                move |this, v: &bool, _, cx| {
                                    let on = *v;
                                    this.workspace.update(cx, |ws, cx| {
                                        ws.set_account_app(&lead, entry, on, cx)
                                    })
                                }
                            })),
                    )
                    .into_any_element(),
            );
            if showing && let Some((at, m)) = server {
                rows.push(
                    div()
                        .w_full()
                        .pl(px(LOGO + 8.))
                        .pb(px(12.))
                        .child(self.mcp_tools_panel(at, m, check, cx))
                        .into_any_element(),
                );
            }
        }
        let id = |what: &str| SharedString::from(format!("mcp-{what}-{}-{i}", family.id()));
        let checking = (account.connections.iter())
            .any(|c| matches!(checks.get(c), Some(McpCheck::Checking(_))));
        let actions = h_flex()
            .w_full()
            .pt(px(8.))
            .gap_2()
            .child(
                Button::new(id("account-check"))
                    .small()
                    .outline()
                    .label(t!("mcp-check"))
                    .loading(checking)
                    .on_click(cx.listener({
                        let lead = lead.clone();
                        move |this, _, _, cx| {
                            this.workspace
                                .update(cx, |ws, cx| ws.check_account(&lead, cx))
                        }
                    })),
            )
            .child(
                Button::new(id("account-again"))
                    .small()
                    .outline()
                    .label(t!("settings-accounts-sign-in-again"))
                    .on_click(cx.listener({
                        let lead = lead.clone();
                        move |this, _, _, cx| {
                            this.workspace
                                .update(cx, |ws, cx| ws.sign_in_connected_account(&lead, &[], cx))
                        }
                    })),
            )
            .child(
                Button::new(id("account-remove"))
                    .small()
                    .ghost()
                    .destructive()
                    .label(t!("mcp-remove-account"))
                    .on_click(cx.listener({
                        let lead = lead.clone();
                        move |this, _, window, cx| {
                            this.close_connection(window, cx);
                            this.workspace
                                .update(cx, |ws, cx| ws.remove_connected_account(&lead, cx))
                        }
                    })),
            );
        v_flex()
            .id(id("account-apps"))
            .test_support()
            .w_full()
            .pb(px(12.))
            .children(rows)
            .child(actions)
            .into_any_element()
    }

    /// The block's last line, where its sign-in can be as Trek or as a client of the user's own.
    fn sign_in_as_line(&self, family: Family, cx: &mut Context<Self>) -> Option<AnyElement> {
        let setup = family.setup()?;
        let ws = self.workspace.read(cx);
        let tools = &ws.settings.tools;
        let (own, saved) = own_client(family, ws);
        let muted = cx.theme().muted_foreground;
        let words = |s: String| {
            #[cfg(any(test, feature = "test-support"))]
            super::shown::text(&s);
            div()
                .text_size(px(text::BODY))
                .line_height(relative(1.5))
                .text_color(muted)
                .child(s)
        };
        let has_trek = setup.trek_client().is_some();
        if !has_trek && tools.oauth_client(setup.vendor).is_none() {
            return None;
        }
        let workspace = self.workspace.clone();
        let choice = has_trek.then(|| {
            let workspace = workspace.clone();
            mcp_family::sign_in_as(
                "mcp-sign-in-as",
                own,
                move |own, window, cx| match own && !saved {
                    // Its client first; it's picked once it's there.
                    true => mcp_family::open(workspace.clone(), family, true, window, cx),
                    false => {
                        workspace.update(cx, |ws, cx| ws.pick_oauth_client(setup.vendor, own, cx))
                    }
                },
                cx,
            )
        });
        let edit = own.then(|| {
            Button::new("mcp-edit-client")
                .small()
                .ghost()
                .label(t!("mcp-edit-client"))
                .on_click(move |_, window, cx| {
                    mcp_family::open(workspace.clone(), family, true, window, cx)
                })
        });
        Some(
            v_flex()
                .id("mcp-sign-in-as-line")
                .test_support()
                .w_full()
                .py(px(8.))
                .gap(px(4.))
                .child(
                    // On a narrow page "Edit client" goes under the choice, not past the edge.
                    h_flex()
                        .w_full()
                        .min_h(px(30.))
                        .flex_wrap()
                        .justify_end()
                        .gap_x(px(8.))
                        .gap_y(px(4.))
                        .child(
                            h_flex()
                                .flex_grow(1.)
                                .flex_wrap()
                                .gap_x(px(8.))
                                .gap_y(px(4.))
                                .child(words(match has_trek {
                                    true => t!("mcp-new-as"),
                                    false => t!("mcp-new-as-own"),
                                }))
                                .children(choice),
                        )
                        .children(edit),
                )
                .when(own, |el| el.child(words(t!("mcp-own-client-note"))))
                .into_any_element(),
        )
    }
}

/// Whether sign-ins to `family` are as the user's own client, and whether there is one.
pub(crate) fn own_client(family: Family, ws: &Workspace) -> (bool, bool) {
    let Some(setup) = family.setup() else {
        return (false, false);
    };
    let tools = &ws.settings.tools;
    let saved = tools.oauth_client(setup.vendor).is_some();
    let own = matches!(
        tools.sign_in_client(setup),
        Some(trek_core::settings::SignInClient::Own(_))
    );
    (own, saved)
}
