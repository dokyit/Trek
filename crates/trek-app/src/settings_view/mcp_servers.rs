//! Settings › Connections, the user's MCP servers: how each stands (checked, signed in, waiting
//! for the browser), its next step (sign in, add a token, sign out), the switches of its tools,
//! and the well-known servers to add in one click (`trek_core::mcp_catalog`): a few on the page,
//! all of them in the integrations sheet (`marketplace`).

use super::SettingsView;
use super::connections::Tone;
use super::marketplace;
use crate::scale::text;
use crate::workspace::{McpCheck, McpSignIn};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use trek_core::mcp_catalog::{self, Access, Entry};
use trek_core::settings::McpServerConfig;

/// What a server's row offers next, beside its usual controls.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NextStep {
    /// Sign in in the browser.
    SignIn,
    /// Paste a token from the user's account; `from` is the page that makes one.
    AddToken {
        from: &'static str,
    },
    /// Give up the sign-in under way.
    Cancel,
    SignOut,
    Nothing,
}

/// "3 tools", "1 tool", "no tools".
fn count(n: usize) -> String {
    match n {
        0 => "no tools".to_string(),
        1 => "1 tool".to_string(),
        n => format!("{n} tools"),
    }
}

/// Who a server is signed in as, for its status line's detail.
fn signed_in_as(m: &McpServerConfig) -> Option<String> {
    let who = m.signed_in_as.trim();
    (m.is_http() && m.signed_in && !who.is_empty()).then(|| format!("as {who}"))
}

/// A server's status line: one of a few exact words (Connected, Off, Checking…, Needs sign-in,
/// Needs a token, Waiting for your browser, or what went wrong in the server's words), then
/// what else is known. A sign-in under way (or why the last one failed) comes before what the
/// last check found. A server the page hasn't checked yet is being checked: the page asks each
/// one that's on as it shows.
pub(crate) fn server_status(
    m: &McpServerConfig,
    check: Option<&McpCheck>,
    sign_in: Option<&McpSignIn>,
) -> (Tone, String, Option<String>) {
    match sign_in {
        Some(McpSignIn::Starting(_)) => {
            return (Tone::Quiet, "Signing in…".into(), None);
        }
        Some(McpSignIn::Waiting { .. }) => {
            return (
                Tone::NeedsYou,
                "Waiting for your browser".into(),
                Some("Approve Trek there, then come back.".into()),
            );
        }
        Some(McpSignIn::Code { url, code, .. }) => {
            let page = url
                .trim_start_matches("https://")
                .trim_end_matches('/')
                .to_string();
            return (
                Tone::NeedsYou,
                format!("Enter the code {code}"),
                Some(format!("At {page}, open in your browser. Then come back.")),
            );
        }
        Some(McpSignIn::Failed(why)) => return (Tone::Bad, why.clone(), None),
        None => {}
    }
    match check {
        Some(McpCheck::Checking(_)) => (Tone::Quiet, "Checking…".into(), None),
        Some(McpCheck::Works(tools)) => {
            let on: Vec<&str> = tools
                .iter()
                .map(String::as_str)
                .filter(|t| m.tool_on(t))
                .collect();
            let off = tools.len() - on.len();
            let mut tools_words = count(tools.len());
            if off > 0 {
                tools_words = format!("{tools_words}, {off} off");
            }
            if !on.is_empty() {
                tools_words = format!("{tools_words} · {}", on.join(", "));
            }
            let detail = match signed_in_as(m) {
                Some(who) => format!("{who} · {tools_words}"),
                None => tools_words,
            };
            match m.enabled {
                true => (Tone::Good, "Connected".into(), Some(detail)),
                false => (Tone::Quiet, "Off".into(), Some(detail)),
            }
        }
        Some(McpCheck::NeedsSignIn(_))
            if !m.signed_in
                && matches!(
                    mcp_catalog::of(m).map(|e| e.access),
                    Some(Access::Token { .. })
                ) =>
        {
            (
                Tone::NeedsYou,
                "Needs a token".into(),
                Some("Make one in your account, then add it here.".into()),
            )
        }
        // One whose sign-in ended says so; one never signed in just needs it.
        Some(McpCheck::NeedsSignIn(_)) => (
            Tone::NeedsYou,
            "Needs sign-in".into(),
            (m.is_http() && m.signed_in).then(|| "Your sign-in ended.".to_string()),
        ),
        Some(McpCheck::Failed(why)) => (Tone::Bad, why.clone(), None),
        None if m.enabled => (Tone::Quiet, "Checking…".into(), signed_in_as(m)),
        None => (Tone::Quiet, "Off".into(), None),
    }
}

/// What a server's row offers next.
pub(crate) fn next_step(
    m: &McpServerConfig,
    check: Option<&McpCheck>,
    sign_in: Option<&McpSignIn>,
) -> NextStep {
    let listed = mcp_catalog::of(m).map(|e| e.access);
    let refused = matches!(check, Some(McpCheck::NeedsSignIn(_)));
    if !m.is_http() {
        // A command that keeps its own sign-in (Microsoft 365's) has Trek run it.
        return match listed {
            Some(Access::DeviceCode) if sign_in.is_some_and(McpSignIn::busy) => NextStep::Cancel,
            Some(Access::DeviceCode) if refused || sign_in.is_some() => NextStep::SignIn,
            _ => NextStep::Nothing,
        };
    }
    if sign_in.is_some_and(McpSignIn::busy) {
        return NextStep::Cancel;
    }
    if m.signed_in && !refused {
        return NextStep::SignOut;
    }
    // A sign-in that failed can be tried again; a listed server that signs in offers it before
    // its first check has said so.
    let signs_in = matches!(listed, Some(Access::SignIn | Access::OwnClient { .. }));
    let wanted =
        refused || sign_in.is_some() || (signs_in && !matches!(check, Some(McpCheck::Works(_))));
    match listed {
        Some(Access::Token { from }) if refused => NextStep::AddToken { from },
        Some(Access::Token { .. }) => NextStep::Nothing,
        _ if wanted => NextStep::SignIn,
        _ => NextStep::Nothing,
    }
}

impl SettingsView {
    /// Server `i`'s mark: its maker's logo when it's a listed one, else an icon for how it's
    /// reached.
    pub(super) fn mcp_mark(m: &McpServerConfig, cx: &App) -> AnyElement {
        match mcp_catalog::of(m) {
            Some(entry) => div()
                .flex_none()
                .mt(px(1.))
                .child(super::marketplace::logo(entry, 28., cx))
                .into_any_element(),
            None if m.is_http() => Self::icon_mark(Icon::new(crate::assets::Lucide::Server), cx),
            None => Self::icon_mark(Icon::new(crate::assets::Lucide::Terminal), cx),
        }
    }

    /// Server `i`'s status line.
    pub(super) fn mcp_server_status(
        i: usize,
        m: &McpServerConfig,
        check: Option<&McpCheck>,
        sign_in: Option<&McpSignIn>,
        cx: &App,
    ) -> AnyElement {
        let (tone, words, detail) = server_status(m, check, sign_in);
        Self::status_line(
            SharedString::from(format!("mcp-status-{i}")),
            tone,
            words,
            detail,
            cx,
        )
    }

    /// The button for server `i`'s next step (sign in, add a token, cancel, sign out), if it
    /// has one.
    pub(super) fn mcp_next_step(
        &self,
        i: usize,
        m: &McpServerConfig,
        check: Option<&McpCheck>,
        sign_in: Option<&McpSignIn>,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let name = m.name.clone();
        let id = |what: &str| SharedString::from(format!("mcp-{what}-{i}"));
        Some(match next_step(m, check, sign_in) {
            NextStep::Nothing => return None,
            NextStep::SignIn => Button::new(id("sign-in"))
                .small()
                .outline()
                .label("Sign in")
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.workspace
                        .update(cx, |ws, cx| ws.sign_in_mcp_server(&name, cx))
                }))
                .into_any_element(),
            NextStep::Cancel => Button::new(id("sign-in-cancel"))
                .small()
                .ghost()
                .label("Cancel")
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.workspace
                        .update(cx, |ws, cx| ws.cancel_mcp_sign_in(&name, cx))
                }))
                .into_any_element(),
            NextStep::SignOut => Button::new(id("sign-out"))
                .small()
                .ghost()
                .label("Sign out")
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.workspace
                        .update(cx, |ws, cx| ws.sign_out_mcp_server(&name, cx))
                }))
                .into_any_element(),
            NextStep::AddToken { from } => h_flex()
                .gap_2()
                .child(
                    Button::new(id("token-page"))
                        .small()
                        .ghost()
                        .label("Get a token")
                        .on_click(move |_, _, cx| cx.open_url(from)),
                )
                .child(
                    Button::new(id("token"))
                        .small()
                        .outline()
                        .label("Add token")
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.add_mcp_token(&name, window, cx)
                        })),
                )
                .into_any_element(),
        })
    }

    /// Load server `name` into the edit row with its token's header named, and put the cursor
    /// where the token goes.
    fn add_mcp_token(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.edit_mcp_server(name, window, cx);
        self.mcp_header_name
            .update(cx, |s, cx| s.set_value("Authorization", window, cx));
        self.mcp_header_value.update(cx, |s, cx| {
            s.set_value("Bearer ", window, cx);
            s.focus(window, cx);
        });
    }

    /// Check each server that's on and not yet checked (nor signing in), as the page shows:
    /// its row says what the check finds, rather than that nobody's asked.
    pub(super) fn check_unchecked_mcp_servers(&self, cx: &mut Context<Self>) {
        let ws = self.workspace.read(cx);
        let unchecked = |s: &&McpServerConfig| {
            s.enabled
                && !ws.mcp_checks.contains_key(&s.name)
                && !ws.mcp_sign_ins.contains_key(&s.name)
        };
        let names: Vec<String> = ws
            .settings
            .tools
            .mcp_servers
            .iter()
            .filter(unchecked)
            .map(|s| s.name.clone())
            .collect();
        if names.is_empty() {
            return;
        }
        // After this frame: the workspace may be drawing it.
        let workspace = self.workspace.clone();
        cx.defer(move |cx| {
            workspace.update(cx, |ws, cx| {
                for name in &names {
                    if !ws.mcp_checks.contains_key(name) && !ws.mcp_sign_ins.contains_key(name) {
                        ws.check_mcp_server(name, cx);
                    }
                }
            })
        });
    }

    /// Show or hide server `name`'s tools. Shown, a server not checked yet is checked: its
    /// tools are what the check finds.
    pub(super) fn toggle_mcp_tools(&mut self, name: &str, cx: &mut Context<Self>) {
        if self.mcp_tools_open.as_deref() == Some(name) {
            self.mcp_tools_open = None;
        } else {
            self.mcp_tools_open = Some(name.to_string());
            let known = matches!(
                self.workspace.read(cx).mcp_checks.get(name),
                Some(McpCheck::Works(_) | McpCheck::Checking(_))
            );
            if !known {
                let name = name.to_string();
                self.workspace
                    .update(cx, |ws, cx| ws.check_mcp_server(&name, cx));
            }
        }
        cx.notify();
    }

    /// Server `i`'s tools, each with its switch, under its row.
    pub(super) fn mcp_tools_panel(
        &self,
        i: usize,
        m: &McpServerConfig,
        check: Option<&McpCheck>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        let words = |text: &str| {
            #[cfg(any(test, feature = "test-support"))]
            super::shown::text(text);
            div()
                .text_size(px(text::BODY))
                .text_color(muted)
                .child(text.to_string())
        };
        let panel = v_flex()
            .id(SharedString::from(format!("mcp-tools-panel-{i}")))
            .test_support()
            .w_full()
            .pl(px(40.))
            .pb(px(14.))
            .gap(px(8.));
        let tools = match check {
            Some(McpCheck::Works(tools)) if !tools.is_empty() => tools,
            Some(McpCheck::Works(_)) => {
                return panel.child(words("It has no tools.")).into_any_element();
            }
            Some(McpCheck::Checking(_)) | None => {
                return panel.child(words("Reading its tools…")).into_any_element();
            }
            Some(McpCheck::NeedsSignIn(_)) => {
                return panel
                    .child(words("Its tools show once it lets Trek in."))
                    .into_any_element();
            }
            Some(McpCheck::Failed(_)) => {
                return panel
                    .child(words("It didn't answer, so its tools aren't known."))
                    .into_any_element();
            }
        };
        let on = tools.iter().filter(|t| m.tool_on(t)).count();
        let all = |id: &str, label: &'static str, to: bool, cx: &mut Context<Self>| {
            let (name, tools) = (m.name.clone(), tools.clone());
            Button::new(SharedString::from(format!("mcp-tools-{id}-{i}")))
                .small()
                .ghost()
                .label(label)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.workspace.update(cx, |ws, cx| {
                        for tool in &tools {
                            ws.set_mcp_tool(&name, tool, to, cx);
                        }
                    })
                }))
        };
        let summary = format!(
            "{on} of {} on. Agents are offered only the ones that are on{}",
            tools.len(),
            if m.is_http() {
                "."
            } else {
                ", from their next session."
            }
        );
        let head = h_flex()
            .w_full()
            .gap_2()
            .child(div().flex_1().min_w_0().child(words(&summary)))
            .when(on < tools.len(), |el| {
                el.child(all("all-on", "All on", true, cx))
            })
            .when(on > 0, |el| el.child(all("all-off", "All off", false, cx)));
        let mono = cx.theme().mono_font_family.clone();
        let rows = tools.iter().enumerate().map(|(j, tool)| {
            let (name, tool_name) = (m.name.clone(), tool.clone());
            h_flex()
                .w(relative(0.5))
                .min_w(px(220.))
                .pr(px(16.))
                .py(px(3.))
                .gap_2()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(px(text::BODY))
                        .font_family(mono.clone())
                        .text_ellipsis()
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .child(tool.clone()),
                )
                .child(
                    Switch::new(SharedString::from(format!("mcp-tool-{i}-{j}")))
                        .small()
                        .checked(m.tool_on(tool))
                        .on_click(cx.listener(move |this, v: &bool, _, cx| {
                            let v = *v;
                            this.workspace
                                .update(cx, |ws, cx| ws.set_mcp_tool(&name, &tool_name, v, cx))
                        })),
                )
        });
        panel
            .child(head)
            .child(h_flex().w_full().flex_wrap().children(rows))
            .into_any_element()
    }

    /// Settings › Connections' integrations: a few well-known servers the user hasn't added,
    /// as cards, and the way into the sheet that has them all.
    pub(super) fn mcp_catalog_section(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        const SHOWN: usize = 4;
        let ws = self.workspace.read(cx);
        let servers = &ws.settings.tools.mcp_servers;
        // The featured ones first, then the rest in the list's order.
        let mut picks: Vec<&'static Entry> = mcp_catalog::featured()
            .chain(mcp_catalog::ENTRIES.iter())
            .filter(|e| !e.added(servers))
            .collect();
        let mut seen = std::collections::HashSet::new();
        picks.retain(|e| seen.insert(e.id));
        picks.truncate(SHOWN);
        let standings: Vec<marketplace::Standing> =
            picks.iter().map(|e| marketplace::standing(e, ws)).collect();
        let workspace = self.workspace.clone();
        let settings = cx.entity().downgrade();
        let cards: Vec<AnyElement> = picks
            .iter()
            .zip(&standings)
            .map(|(entry, standing)| {
                let (entry, ws, settings) = (*entry, workspace.clone(), settings.clone());
                marketplace::card(
                    entry,
                    standing,
                    false,
                    "mcp-listed",
                    &workspace,
                    move |window, cx| {
                        marketplace::open(ws.clone(), settings.clone(), Some(entry), window, cx)
                    },
                    cx,
                )
            })
            .collect();
        let mut rows = v_flex().w_full().gap(px(10.));
        let mut cards = cards.into_iter();
        while let Some(first) = cards.next() {
            let second = cards.next().unwrap_or_else(marketplace::card_spacer);
            rows = rows.child(h_flex().w_full().gap(px(10.)).child(first).child(second));
        }
        let browse = {
            let ws = self.workspace.clone();
            let settings = cx.entity().downgrade();
            Button::new("mcp-browse")
                .outline()
                .icon(crate::assets::Lucide::Blocks)
                .label(format!(
                    "Browse all {} integrations",
                    mcp_catalog::ENTRIES.len()
                ))
                .on_click(move |_, window, cx| {
                    marketplace::open(ws.clone(), settings.clone(), None, window, cx)
                })
        };
        vec![
            Self::heading("Integrations", cx),
            Self::note(
                &format!(
                    "Servers from Linear, GitHub, Stripe, Sentry and many more, each at the address its maker documents. Add one, and Trek signs in to it in your browser where it asks for that, keeps the sign-in in {}, and hands the server to every agent.",
                    crate::words::words().your_credential_store
                ),
                cx,
            ),
            div().pt(px(12.)).child(rows).into_any_element(),
            h_flex().pt(px(12.)).child(browse).into_any_element(),
        ]
    }
}

#[cfg(test)]
mod tests {
    // Not `super::*`: the gpui glob import brings its own `test` attribute.
    use super::{NextStep, next_step, server_status};
    use crate::settings_view::connections::Tone;
    use crate::workspace::{McpCheck, McpSignIn};
    use trek_core::mcp_catalog;
    use trek_core::settings::McpServerConfig;

    fn linear() -> McpServerConfig {
        mcp_catalog::at("https://mcp.linear.app/mcp")
            .unwrap()
            .server()
    }

    #[test]
    fn a_servers_status_says_where_its_sign_in_stands() {
        let mut m = linear();
        let needs = McpCheck::NeedsSignIn("Needs a sign-in or a token.".into());
        // Just added: the next step is to sign in, before any check has said so.
        assert_eq!(next_step(&m, None, None), NextStep::SignIn);
        assert_eq!(next_step(&m, Some(&needs), None), NextStep::SignIn);
        assert_eq!(
            server_status(&m, Some(&needs), None),
            (Tone::NeedsYou, "Needs sign-in".into(), None)
        );
        // Not checked yet: the page is checking it.
        assert_eq!(server_status(&m, None, None).1, "Checking…");
        // Under way: what's happening, and the way out.
        let waiting = McpSignIn::Waiting {
            id: 1,
            url: "https://mcp.linear.app/authorize".into(),
        };
        assert_eq!(
            next_step(&m, Some(&needs), Some(&waiting)),
            NextStep::Cancel
        );
        assert_eq!(
            server_status(&m, Some(&needs), Some(&waiting)).1,
            "Waiting for your browser"
        );
        // It failed: why, and another go.
        let failed = McpSignIn::Failed("It was declined in the browser.".into());
        assert_eq!(
            server_status(&m, Some(&needs), Some(&failed)),
            (Tone::Bad, "It was declined in the browser.".into(), None)
        );
        assert_eq!(next_step(&m, Some(&needs), Some(&failed)), NextStep::SignIn);
        // Signed in: who as, its tools (less the ones off), and the way out.
        (m.signed_in, m.signed_in_as) = (true, "pat@example.com".into());
        m.set_tool("delete_issue", false);
        let works = McpCheck::Works(vec![
            "list_issues".into(),
            "delete_issue".into(),
            "create_issue".into(),
        ]);
        assert_eq!(
            server_status(&m, Some(&works), None),
            (
                Tone::Good,
                "Connected".into(),
                Some("as pat@example.com · 3 tools, 1 off · list_issues, create_issue".into())
            )
        );
        assert_eq!(next_step(&m, Some(&works), None), NextStep::SignOut);
        assert_eq!(
            server_status(&m, None, None),
            (
                Tone::Quiet,
                "Checking…".into(),
                Some("as pat@example.com".into())
            )
        );
        // The sign-in ended: it needs one again, and says why.
        let ended = McpCheck::NeedsSignIn("Your sign-in ended. Sign in again.".into());
        assert_eq!(
            server_status(&m, Some(&ended), None),
            (
                Tone::NeedsYou,
                "Needs sign-in".into(),
                Some("Your sign-in ended.".into())
            )
        );
        assert_eq!(next_step(&m, Some(&ended), None), NextStep::SignIn);
        // No name from the sign-in: no "as".
        m.signed_in_as.clear();
        assert_eq!(
            server_status(&m, Some(&works), None).2.as_deref(),
            Some("3 tools, 1 off · list_issues, create_issue")
        );
    }

    #[test]
    fn other_servers_keep_their_plain_status() {
        // A server that takes a token says so, and where to get one.
        let github = mcp_catalog::at("https://api.githubcopilot.com/mcp/")
            .unwrap()
            .server();
        let needs = McpCheck::NeedsSignIn("Needs a sign-in or a token.".into());
        assert_eq!(next_step(&github, None, None), NextStep::Nothing);
        assert!(matches!(
            next_step(&github, Some(&needs), None),
            NextStep::AddToken { from } if from.starts_with("https://github.com/")
        ));
        assert_eq!(server_status(&github, Some(&needs), None).0, Tone::NeedsYou);
        assert_eq!(
            server_status(&github, Some(&needs), None).1,
            "Needs a token"
        );
        // One that needs nothing has no step.
        let open = mcp_catalog::at("https://mcp.context7.com/mcp")
            .unwrap()
            .server();
        assert_eq!(next_step(&open, None, None), NextStep::Nothing);
        let works = McpCheck::Works(vec!["resolve".into()]);
        assert_eq!(
            server_status(&open, Some(&works), None),
            (
                Tone::Good,
                "Connected".into(),
                Some("1 tool · resolve".into())
            )
        );
        // A server of the user's own that answers 401 can try a sign-in; a command never.
        let own = McpServerConfig::http("mine", "https://mcp.example.com/mcp", vec![]);
        assert_eq!(next_step(&own, None, None), NextStep::Nothing);
        assert_eq!(next_step(&own, Some(&needs), None), NextStep::SignIn);
        let mut command = McpServerConfig::stdio("fs", "npx", vec![]);
        assert_eq!(next_step(&command, Some(&needs), None), NextStep::Nothing);
        command.enabled = false;
        assert_eq!(
            server_status(&command, Some(&works), None),
            (Tone::Quiet, "Off".into(), Some("1 tool · resolve".into()))
        );
        assert_eq!(
            server_status(&command, None, None),
            (Tone::Quiet, "Off".into(), None)
        );
        assert_eq!(
            server_status(&open, Some(&McpCheck::Failed("No answer.".into())), None),
            (Tone::Bad, "No answer.".into(), None)
        );
    }
}
