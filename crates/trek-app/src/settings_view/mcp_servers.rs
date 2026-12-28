//! Settings › Connections, the user's MCP servers: a row for each (how it stands, its next step,
//! its switch) with the rest in its Details (its address, its tools and their switches, edit,
//! sign out, remove), and "Add a connection": one field that finds a well-known server
//! (`trek_core::mcp_catalog`) or takes the address, command or pasted config of any other. A
//! few well-known ones show as tiles, all of them in the integrations sheet (`marketplace`).

use super::SettingsView;
use super::connections::{OwnApp, Tone};
use super::marketplace;
use crate::scale::text;
use crate::workspace::{McpCheck, McpSignIn, SettingsSection};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, IconName, Sizable as _, StyledExt as _, h_flex,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use trek_core::mcp_accounts::Row;
use trek_core::mcp_catalog::{self, Access, Entry};
use trek_core::settings::McpServerConfig;
use trek_i18n::{Said, said, t};

/// Whether what's in Connections' field is a server to add (an address, a command line, a
/// pasted config) rather than an app to look for.
pub(crate) fn is_server(text: &str) -> bool {
    /// What a README's command starts with. On its own each is a word to search for.
    const RUNNERS: [&str; 17] = [
        "bun", "bunx", "claude", "codex", "deno", "docker", "env", "go", "java", "node", "npm",
        "npx", "pipx", "pnpm", "python", "python3", "uvx",
    ];
    let text = text.trim().trim_start_matches("$ ").trim_start();
    if text.starts_with(['{', '"']) {
        return true;
    }
    let mut words = text.split_whitespace();
    let Some(first) = words.next() else {
        return false;
    };
    let more = words.next().is_some();
    first.contains(['/', '\\', '='])
        || more && (RUNNERS.contains(&first) || first == "uv" || text.contains(" -"))
}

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
fn count(n: usize) -> Said {
    match n {
        0 => said!("mcp-tools-none"),
        n => said!("mcp-tools", count = n),
    }
}

/// Who a server is signed in as, for its status line's detail.
fn signed_in_as(m: &McpServerConfig) -> Option<Said> {
    let who = m.signed_in_as.trim();
    (m.is_http() && m.signed_in && !who.is_empty()).then(|| said!("mcp-as", who = who))
}

/// A server's status line: one of a few exact words (Connected, Off, Checking…, Not signed in
/// yet, Needs sign-in, Needs a token, Waiting for your browser, or what went wrong in the
/// server's words), then what else is known: who it's signed in as, and how many tools it has
/// (its details name them). A sign-in under way (or why the last one failed) comes before what the
/// last check found. A server the page hasn't checked yet is being checked: the page asks each
/// one that's on as it shows.
pub(crate) fn server_status(
    m: &McpServerConfig,
    check: Option<&McpCheck>,
    sign_in: Option<&McpSignIn>,
) -> (Tone, Said, Option<Said>) {
    match sign_in {
        Some(McpSignIn::Starting(_)) => {
            return (Tone::Quiet, said!("settings-signing-in"), None);
        }
        Some(McpSignIn::Waiting { .. }) => {
            return (
                Tone::NeedsYou,
                said!("mcp-waiting"),
                Some(said!("mcp-waiting-note")),
            );
        }
        Some(McpSignIn::OnPhone(_)) => return (Tone::NeedsYou, said!("mcp-on-phone"), None),
        Some(McpSignIn::Code { url, code, .. }) => {
            let page = url
                .trim_start_matches("https://")
                .trim_end_matches('/')
                .to_string();
            return (
                Tone::NeedsYou,
                said!("mcp-code", code = code),
                Some(said!("mcp-code-page", page = page)),
            );
        }
        Some(McpSignIn::Failed(why)) => return (Tone::Bad, why.clone(), None),
        None => {}
    }
    match check {
        Some(McpCheck::Checking(_)) => (Tone::Quiet, said!("connections-checking"), None),
        Some(McpCheck::Works(tools)) => {
            let off = tools.iter().filter(|t| !m.tool_on(t)).count();
            let mut tools_words = count(tools.len());
            if off > 0 {
                tools_words = said!("mcp-tools-off", tools = tools_words, off = off);
            }
            let detail = match signed_in_as(m) {
                Some(who) => who.and(" · ", tools_words),
                None => tools_words,
            };
            match m.enabled {
                true => (Tone::Good, said!("connections-connected"), Some(detail)),
                false => (Tone::Quiet, said!("settings-off"), Some(detail)),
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
                said!("mcp-needs-token"),
                Some(said!("mcp-needs-token-note")),
            )
        }
        // One never signed in to is kept from agents until it is.
        Some(McpCheck::NeedsSignIn(_)) if m.needs_sign_in() => (
            Tone::NeedsYou,
            said!("mcp-not-signed-in"),
            Some(said!("mcp-not-signed-in-note")),
        ),
        // One whose sign-in ended says so; one Trek doesn't list just needs one.
        Some(McpCheck::NeedsSignIn(_)) => (
            Tone::NeedsYou,
            said!("mcp-needs-sign-in"),
            (m.is_http() && m.signed_in).then(|| said!("mcp-ended-note")),
        ),
        Some(McpCheck::Failed(why)) => (Tone::Bad, why.clone(), None),
        None if m.enabled => (Tone::Quiet, said!("connections-checking"), signed_in_as(m)),
        None => (Tone::Quiet, said!("settings-off"), None),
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

/// "6 servers in Claude Code, 2 in Codex": how many each agent loads by itself, and Claude
/// Code's plugins where it has nothing else.
fn agents_own_words(servers: &[(&str, Vec<String>)], plugins: usize) -> String {
    let mut said: Vec<String> = servers
        .iter()
        .enumerate()
        .map(|(i, (agent, names))| match i {
            0 => t!("mcp-own-servers", count = names.len(), agent = *agent),
            _ => t!("mcp-own-more", count = names.len(), agent = *agent),
        })
        .collect();
    if said.is_empty() {
        said.push(t!("mcp-own-plugins", count = plugins));
    }
    said.join(", ")
}

impl SettingsView {
    /// Server `i`'s mark: its maker's logo when it's a listed one, else an icon for how it's
    /// reached.
    pub(super) fn mcp_mark(m: &McpServerConfig, cx: &App) -> AnyElement {
        match mcp_catalog::of(m) {
            Some(entry) => div()
                .flex_none()
                .mt(px(2.))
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
            words.shown().into_owned(),
            detail.map(|d| d.shown().into_owned()),
            cx,
        )
    }

    /// The button for server `i`'s next step (sign in, add a token, cancel), if it has one.
    /// Signing out is in its details: nothing the row is waiting for.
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
            NextStep::Nothing | NextStep::SignOut => return None,
            NextStep::SignIn => h_flex()
                .gap_1()
                .child(
                    Button::new(id("sign-in"))
                        .small()
                        .outline()
                        .label(t!("settings-sign-in"))
                        .on_click(cx.listener({
                            let name = name.clone();
                            move |this, _, _, cx| {
                                this.workspace
                                    .update(cx, |ws, cx| ws.sign_in_mcp_server(&name, cx))
                            }
                        })),
                )
                // Never signed in to, it's of no use yet: it can go as well.
                .when(m.needs_sign_in(), |el| {
                    el.child(
                        Button::new(id("remove"))
                            .small()
                            .ghost()
                            .label(t!("settings-remove"))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.close_connection(window, cx);
                                this.workspace
                                    .update(cx, |ws, cx| ws.remove_mcp_server(&name, cx))
                            })),
                    )
                })
                .into_any_element(),
            NextStep::Cancel => Button::new(id("sign-in-cancel"))
                .small()
                .ghost()
                .label(t!("connections-cancel"))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.workspace
                        .update(cx, |ws, cx| ws.cancel_mcp_sign_in(&name, cx))
                }))
                .into_any_element(),
            NextStep::AddToken { from } => h_flex()
                .gap_2()
                .child(
                    Button::new(id("token-page"))
                        .small()
                        .ghost()
                        .label(t!("mcp-get-token"))
                        .on_click(move |_, _, cx| cx.open_url(from)),
                )
                .child(
                    Button::new(id("token"))
                        .small()
                        .outline()
                        .label(t!("mcp-add-token"))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.add_mcp_token(&name, window, cx)
                        })),
                )
                .into_any_element(),
        })
    }

    /// Open server `name`'s details to be edited with its token's header named, and put the
    /// cursor where the token goes.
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

    /// Show or hide server `name`'s details. Shown, a server not checked yet is checked: its
    /// tools are what the check finds.
    fn toggle_mcp_details(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        // An edit left half done goes with the details it's in.
        if self.mcp_editing.is_some() {
            self.cancel_mcp_edit(window, cx);
        }
        if self.mcp_open.as_deref() == Some(name) {
            self.mcp_open = None;
        } else {
            self.mcp_open = Some(name.to_string());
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

    /// Server `i`'s tools, each with its switch, in its details.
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
            .gap(px(8.));
        let tools = match check {
            Some(McpCheck::Works(tools)) if !tools.is_empty() => tools,
            Some(McpCheck::Works(_)) => {
                return panel
                    .child(words(&t!("mcp-tools-empty")))
                    .into_any_element();
            }
            Some(McpCheck::Checking(_)) | None => {
                return panel
                    .child(words(&t!("mcp-tools-reading")))
                    .into_any_element();
            }
            Some(McpCheck::NeedsSignIn(_)) => {
                return panel
                    .child(words(&t!("mcp-tools-locked")))
                    .into_any_element();
            }
            Some(McpCheck::Failed(_)) => {
                return panel
                    .child(words(&t!("mcp-tools-unknown")))
                    .into_any_element();
            }
        };
        let on = tools.iter().filter(|t| m.tool_on(t)).count();
        let all = |id: &str, label: String, to: bool, cx: &mut Context<Self>| {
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
        let summary = if m.is_http() {
            t!("mcp-tools-on", on = on, count = tools.len())
        } else {
            t!("mcp-tools-on-next", on = on, count = tools.len())
        };
        let head = h_flex()
            .w_full()
            .gap_2()
            .child(div().flex_1().min_w_0().child(words(&summary)))
            .when(on < tools.len(), |el| {
                el.child(all("all-on", t!("mcp-tools-all-on"), true, cx))
            })
            .when(on > 0, |el| {
                el.child(all("all-off", t!("mcp-tools-all-off"), false, cx))
            });
        let mono = cx.theme().mono_font_family.clone();
        let rows = tools.iter().enumerate().map(|(j, tool)| {
            let (name, tool_name) = (m.name.clone(), tool.clone());
            h_flex()
                .w(relative(0.5))
                .min_w(px(220.))
                .pr(px(16.))
                .py(px(4.))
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

    /// The user's own servers: a row for each, with its details under the one that's open; and
    /// a block for a family of them, with its accounts (`mcp_groups`).
    pub(super) fn mcp_server_rows(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        self.check_unchecked_mcp_servers(cx);
        let rows = self.workspace.read(cx).connection_rows();
        rows.into_iter()
            .filter_map(|row| match row {
                Row::Group(group) => Some(self.mcp_group(&group, cx)),
                Row::One(name) => self.mcp_server_row(&name, cx),
            })
            .collect()
    }

    /// The row of a connection by itself.
    fn mcp_server_row(&mut self, name: &str, cx: &mut Context<Self>) -> Option<AnyElement> {
        let ws = self.workspace.read(cx);
        let servers = ws.settings.tools.mcp_servers.clone();
        let (checks, sign_ins) = (ws.mcp_checks.clone(), ws.mcp_sign_ins.clone());
        let i = servers.iter().position(|s| s.name == name)?;
        let m = &servers[i];
        let (check, sign_in) = (checks.get(&m.name), sign_ins.get(&m.name));
        let open = self.mcp_open.as_deref() == Some(m.name.as_str());
        let name = m.name.clone();
        let controls = h_flex()
            .gap_1()
            .children(
                self.mcp_next_step(i, m, check, sign_in, cx)
                    .map(|step| div().pr_1().child(step)),
            )
            .child(
                Button::new(SharedString::from(format!("mcp-details-{i}")))
                    .small()
                    .ghost()
                    .label(if open {
                        t!("connections-hide")
                    } else {
                        t!("connections-details")
                    })
                    .accessibility_label(t!("mcp-details-of", name = &m.name))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.toggle_mcp_details(&name, window, cx)
                    })),
            )
            .child(
                div().pl_1().child(
                    Switch::new(SharedString::from(format!("mcp-on-{i}")))
                        .checked(m.enabled)
                        .on_click(cx.listener(move |this, v: &bool, _, cx| {
                            let v = *v;
                            this.workspace.update(cx, |ws, cx| {
                                if let Some(m) = ws.settings.tools.mcp_servers.get_mut(i) {
                                    m.enabled = v;
                                }
                                ws.save_settings(cx);
                            })
                        })),
                ),
            );
        let (_, _, detail) = server_status(m, check, sign_in);
        // A listed server has its maker's name; whose account it is stands beside it
        // where the status line doesn't say.
        let shown = match mcp_catalog::of(m) {
            Some(entry) if entry.takes_accounts() || entry.id == m.name => entry.name.to_string(),
            _ => m.name.clone(),
        };
        let who = m.signed_in_as.trim();
        let who =
            (!who.is_empty() && !detail.is_some_and(|d| d.contains(who))).then(|| who.to_string());
        let title = h_flex().gap(px(8.)).child(shown).children(who.map(|who| {
            div()
                .text_size(px(text::BODY))
                .font_normal()
                .text_color(cx.theme().muted_foreground)
                .child(who)
        }));
        let row = Self::integration(
            Self::mcp_mark(m, cx),
            title,
            "",
            Self::mcp_server_status(i, m, check, sign_in, cx),
            controls,
            cx,
        );
        if !open {
            return Some(row);
        }
        let details = self.mcp_details(i, m, check, true, cx);
        Some(
            v_flex()
                .w_full()
                .child(row)
                .child(details)
                .into_any_element(),
        )
    }

    /// Server `i`'s details, under its row: what it runs or its address (or the fields to
    /// change that), what can be done with it, and its tools. `another`: it offers another
    /// account, which a block of several has at its top.
    pub(super) fn mcp_details(
        &self,
        i: usize,
        m: &McpServerConfig,
        check: Option<&McpCheck>,
        another: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        let mono = theme.mono_font_family.clone();
        let id = |what: &str| SharedString::from(format!("mcp-{what}-{i}"));
        let editing = self.mcp_editing.as_deref() == Some(m.name.as_str());
        let mut sends: Vec<String> = vec![];
        let headers: Vec<&str> = m.headers.iter().map(|h| h.name.as_str()).collect();
        if !headers.is_empty() {
            sends.push(t!("mcp-sends", headers = headers.join(", ")));
        }
        let env: Vec<&str> = m.env.iter().map(|e| e.name.as_str()).collect();
        if !env.is_empty() {
            sends.push(t!("mcp-runs-with", names = env.join(", ")));
        }
        let about = v_flex()
            .id(id("about"))
            .test_support()
            .w_full()
            .gap(px(2.))
            .child(
                div()
                    .font_family(mono)
                    .text_size(px(text::LABEL))
                    .line_height(relative(1.5))
                    .text_color(muted)
                    .child(m.summary()),
            )
            .when(!sends.is_empty(), |el| {
                el.child(
                    div()
                        .text_size(px(text::LABEL))
                        .text_color(muted)
                        .child(sends.join(" ")),
                )
            });
        #[cfg(any(test, feature = "test-support"))]
        {
            super::shown::text(&m.summary());
            super::shown::text(&sends.join(" "));
        }
        let another = mcp_catalog::of(m).filter(|e| another && e.takes_accounts());
        let signs_out = next_step(m, check, None) == NextStep::SignOut;
        let named = || m.name.clone();
        let actions = h_flex()
            .w_full()
            .flex_wrap()
            .gap_2()
            .child(
                Button::new(id("check"))
                    .small()
                    .outline()
                    .icon(IconName::RefreshCw)
                    .label(t!("mcp-check"))
                    .loading(matches!(check, Some(McpCheck::Checking(_))))
                    .on_click(cx.listener({
                        let name = named();
                        move |this, _, _, cx| {
                            this.workspace
                                .update(cx, |ws, cx| ws.check_mcp_server(&name, cx))
                        }
                    })),
            )
            .child(
                Button::new(id("edit"))
                    .small()
                    .outline()
                    .icon(crate::assets::Lucide::Pencil)
                    .label(t!("connections-edit"))
                    .on_click(cx.listener({
                        let name = named();
                        move |this, _, window, cx| this.edit_mcp_server(&name, window, cx)
                    })),
            )
            .children(another.map(|entry| {
                Button::new(id("another"))
                    .small()
                    .outline()
                    .icon(IconName::Plus)
                    .label(t!("mcp-add-account"))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.workspace.update(cx, |ws, cx| {
                            ws.add_mcp_account(entry, cx);
                        })
                    }))
            }))
            .when(signs_out, |el| {
                el.child(
                    Button::new(id("sign-out"))
                        .small()
                        .ghost()
                        .label(t!("mcp-sign-out"))
                        .on_click(cx.listener({
                            let name = named();
                            move |this, _, _, cx| {
                                this.workspace
                                    .update(cx, |ws, cx| ws.sign_out_mcp_server(&name, cx))
                            }
                        })),
                )
            })
            .child(
                Button::new(id("del"))
                    .small()
                    .ghost()
                    .icon(IconName::Delete)
                    .destructive()
                    .label(t!("settings-remove"))
                    .on_click(cx.listener({
                        let name = named();
                        move |this, _, window, cx| {
                            this.close_connection(window, cx);
                            // Its tokens go with it; another account of its kind stays.
                            this.workspace
                                .update(cx, |ws, cx| ws.remove_mcp_server(&name, cx))
                        }
                    })),
            );
        v_flex()
            .id(id("details-panel"))
            .test_support()
            .w_full()
            .pl(px(40.)) // scale: ok, under the words, past the mark
            .pb(px(16.))
            .gap(px(12.))
            .map(|el| {
                if editing {
                    el.child(self.mcp_edit_form(m, cx))
                } else {
                    el.child(about)
                        .child(actions)
                        .child(self.mcp_tools_panel(i, m, check, cx))
                }
            })
            .into_any_element()
    }

    /// The fields that change a server, in its details.
    fn mcp_edit_form(&self, m: &McpServerConfig, cx: &mut Context<Self>) -> AnyElement {
        let remote = trek_core::settings::is_mcp_url(&self.mcp_command.read(cx).value());
        let keeps = !m.env.is_empty() || !m.headers.is_empty();
        let saving = self.mcp_is_saving(cx);
        v_flex()
            .id("mcp-editing")
            .test_support()
            .w_full()
            .gap_2()
            .child(
                h_flex()
                    .w_full()
                    .gap_2()
                    .child(
                        div()
                            .w(px(150.))
                            .flex_none()
                            .child(Input::new(&self.mcp_name).id("mcp-edit-name").small()),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(Input::new(&self.mcp_command).id("mcp-edit-command").small()),
                    ),
            )
            .when(remote, |el| el.child(self.mcp_header_row()))
            .when(keeps, |el| {
                el.child(
                    div()
                        .text_size(px(text::LABEL))
                        .text_color(cx.theme().muted_foreground)
                        .child(t!("mcp-value-kept")),
                )
            })
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        Button::new("mcp-save")
                            .small()
                            .primary()
                            .label(if saving {
                                t!("connections-saving")
                            } else {
                                t!("connections-save")
                            })
                            .loading(saving)
                            .on_click(
                                cx.listener(|this, _, window, cx| this.add_mcp_server(window, cx)),
                            ),
                    )
                    .child(
                        Button::new("mcp-cancel")
                            .small()
                            .ghost()
                            .label(t!("connections-cancel"))
                            .disabled(saving)
                            .on_click(
                                cx.listener(|this, _, window, cx| this.cancel_mcp_edit(window, cx)),
                            ),
                    ),
            )
            .into_any_element()
    }

    /// A remote server may want a token: its header goes along, its value to the Keychain.
    fn mcp_header_row(&self) -> AnyElement {
        h_flex()
            .id("mcp-header-row")
            .test_support()
            .w_full()
            .gap_2()
            .child(
                div().w(px(150.)).flex_none().child(
                    Input::new(&self.mcp_header_name)
                        .id("mcp-header-name")
                        .small(),
                ),
            )
            .child(
                div().flex_1().min_w_0().child(
                    Input::new(&self.mcp_header_value)
                        .id("mcp-header-value")
                        .small(),
                ),
            )
            .into_any_element()
    }

    /// Return, or Add, in Connections' field: adds the server there, or opens the app it finds.
    pub(super) fn find_entered(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.mcp_find.read(cx).value().trim().to_string();
        if text.is_empty() || self.mcp_adding {
            return;
        }
        let found = mcp_catalog::search(&text);
        if is_server(&text) || found.is_empty() && OwnApp::matching(&text).is_empty() {
            // An edit half done elsewhere isn't what this adds.
            if self.mcp_editing.is_some() {
                self.cancel_mcp_edit(window, cx);
            }
            return self.add_mcp_server(window, cx);
        }
        if let Some(app) = OwnApp::matching(&text).first() {
            return self.open_own_app(*app, window, cx);
        }
        let (ws, settings) = (self.workspace.clone(), cx.entity().downgrade());
        let first = found.first().copied();
        window.defer(cx, move |window, cx| {
            marketplace::open(ws, settings, first, window, cx)
        });
    }

    /// "Add a connection": one field that finds an app or takes a server of the user's own,
    /// then what it finds as tiles (with nothing typed, the apps Trek connects itself that
    /// aren't here yet, in `own`, and a few well-known ones).
    pub(super) fn add_connection_section(
        &mut self,
        first: bool,
        own: Vec<OwnApp>,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        /// Listed ones shown before anything's typed, and at most for a search.
        const SHOWN: usize = 6;
        const FOUND: usize = 12;
        let text = self.mcp_find.read(cx).value().trim().to_string();
        let ours = is_server(&text);
        let ws = self.workspace.read(cx);
        let servers = &ws.settings.tools.mcp_servers;
        let searching = !text.is_empty() && !ours;
        let (own, picks, found) = if searching {
            let mut found = mcp_catalog::search(&text);
            let n = found.len();
            found.truncate(FOUND);
            (OwnApp::matching(&text), found, n)
        } else {
            // The featured ones first, then the rest in the list's order.
            let mut picks: Vec<&'static Entry> = mcp_catalog::featured()
                .chain(mcp_catalog::ENTRIES.iter())
                .filter(|e| !e.added(servers))
                .collect();
            let mut seen = std::collections::HashSet::new();
            picks.retain(|e| seen.insert(e.id));
            // Full rows of three, the apps Trek connects itself among them.
            picks.truncate((SHOWN + own.len()) / 3 * 3 - own.len());
            (own, picks, 0)
        };
        let nothing = searching && own.is_empty() && picks.is_empty();
        let managers = if searching {
            marketplace::managers_named(&text)
        } else {
            vec![]
        };
        let view = cx.entity();
        let workspace = self.workspace.clone();
        let mut tiles: Vec<AnyElement> = own
            .into_iter()
            .map(|app| {
                let view = view.clone();
                Self::own_app_tile(
                    app,
                    move |window, cx| {
                        view.update(cx, |this, cx| this.open_own_app(app, window, cx))
                    },
                    cx,
                )
            })
            .collect();
        tiles.extend(picks.into_iter().map(|entry| {
            let standing = marketplace::standing(entry, self.workspace.read(cx));
            let (ws, settings) = (workspace.clone(), view.downgrade());
            marketplace::tile(
                entry,
                &standing,
                "mcp-listed",
                &workspace,
                move |window, cx| {
                    marketplace::open(ws.clone(), settings.clone(), Some(entry), window, cx)
                },
                cx,
            )
        }));
        // The last row's tiles keep the width of the others'.
        let short = (3 - tiles.len() % 3) % 3;
        tiles.extend((0..short).map(|_| marketplace::tile_spacer()));

        let all = mcp_catalog::ENTRIES.len();
        let theme = cx.theme().clone();
        let muted = theme.muted_foreground;
        let editing = self.mcp_editing.is_some();
        let remote = trek_core::settings::is_mcp_url(&text);
        let field = v_flex()
            .w_full()
            .gap_2()
            .child(
                h_flex()
                    .w_full()
                    .gap_2()
                    .child(
                        div().flex_1().min_w_0().child(
                            Input::new(&self.mcp_find)
                                .id("mcp-command")
                                .small()
                                .cleanable(true)
                                .prefix(
                                    Icon::new(IconName::Search).size(px(14.)).text_color(muted),
                                ),
                        ),
                    )
                    .child(
                        Button::new("mcp-add")
                            .small()
                            .outline()
                            .label(if self.mcp_adding {
                                t!("connections-saving")
                            } else {
                                t!("connections-add")
                            })
                            .loading(self.mcp_adding)
                            .disabled(!(ours || nothing))
                            .on_click(
                                cx.listener(|this, _, window, cx| this.find_entered(window, cx)),
                            ),
                    ),
            )
            // A server of the user's own can have a name, and a remote one a token.
            .when((ours || nothing && managers.is_empty()) && !editing, |el| {
                el.child(
                    h_flex().w_full().child(
                        div()
                            .w(px(150.))
                            .child(Input::new(&self.mcp_name).id("mcp-name").small()),
                    ),
                )
                .when(remote, |el| el.child(self.mcp_header_row()))
            });
        let browse = {
            let (ws, settings) = (self.workspace.clone(), cx.entity().downgrade());
            Button::new("mcp-browse")
                .small()
                .outline()
                .label(t!("mcp-browse-all", all = all))
                .on_click(move |_, window, cx| {
                    marketplace::open(ws.clone(), settings.clone(), None, window, cx)
                })
        };
        let words = |text: String| {
            #[cfg(any(test, feature = "test-support"))]
            super::shown::text(&text);
            div()
                .text_size(px(text::BODY))
                .text_color(muted)
                .child(text)
        };
        let about = t!("mcp-add-connection-note", all = all);
        let heading = if first {
            self.first_section(None, &t!("mcp-add-connection"), &about, cx)
        } else {
            self.section(None, &t!("mcp-add-connection"), &about, cx)
        };
        let mut out = vec![heading, field.into_any_element()];
        if !tiles.is_empty() {
            // The tiles' own margins reach past the column, so their edges meet its edges.
            out.push(
                v_flex()
                    .w_full()
                    .child(h_flex().flex_wrap().pt(px(12.)).mx(px(-4.)).children(tiles))
                    .into_any_element(),
            );
        }
        if !managers.is_empty() {
            let names: Vec<&str> = managers.iter().map(|p| p.name()).collect();
            out.push(
                h_flex()
                    .pt(px(12.))
                    .gap_2()
                    .child(words(t!(
                        "mcp-in-passwords",
                        count = names.len(),
                        names = names.join(", ")
                    )))
                    .child(
                        Button::new("mcp-find-passwords")
                            .small()
                            .outline()
                            .label(t!("settings-open"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.managers.ask_for(managers.iter().copied());
                                this.workspace.update(cx, |ws, cx| {
                                    ws.open_settings(SettingsSection::PasswordManagers, cx)
                                })
                            })),
                    )
                    .into_any_element(),
            );
        } else if nothing {
            out.push(
                div()
                    .id("mcp-find-nothing")
                    .test_support()
                    .pt(px(12.))
                    .child(words(t!("mcp-no-app", text = text)))
                    .into_any_element(),
            );
        }
        out.push(
            h_flex()
                .pt(px(8.))
                .gap_3()
                .child(browse)
                .when(found > FOUND, |el| {
                    el.child(words(t!("mcp-found-more", shown = FOUND, count = found)))
                })
                .into_any_element(),
        );
        out
    }

    /// What each agent loads by itself: one row with the counts, and which they are once asked.
    pub(super) fn agents_own_section(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(probe) = self.tools.value.as_ref() else {
            // Read off the main thread: it's the page's last part, so it comes in with no word.
            return vec![div().id("tools-reading").test_support().into_any_element()];
        };
        let servers: Vec<(&str, Vec<String>)> = probe
            .agent_mcp
            .iter()
            .filter(|(_, names)| !names.is_empty())
            .cloned()
            .collect();
        let plugins = probe.plugins.clone();
        if servers.is_empty() && plugins.is_empty() {
            return vec![];
        }
        let summary = agents_own_words(&servers, plugins.len());
        let open = self.agents_own_open;
        let head = Self::plain_row(
            "agents-own-row",
            Self::icon_mark(crate::icons::Mark::Connections, cx),
            summary,
            t!("mcp-own-note"),
            Button::new("agents-own-show")
                .small()
                .outline()
                .label(if open {
                    t!("connections-hide")
                } else {
                    t!("connections-show")
                })
                .on_click(cx.listener(|this, _, _, cx| {
                    this.agents_own_open = !this.agents_own_open;
                    cx.notify();
                })),
            cx,
        );
        let mut rows = vec![head];
        if open {
            rows.extend(
                servers
                    .into_iter()
                    .map(|(agent, names)| (agent.to_string(), names))
                    .chain((!plugins.is_empty()).then(|| (t!("mcp-own-claude-plugins"), plugins)))
                    .map(|(whose, names)| Self::row(whose, names.join(", "), div(), cx)),
            );
        }
        vec![
            self.section(None, &t!("mcp-own"), "", cx),
            crate::ui::group(rows, cx),
        ]
    }
}

#[cfg(test)]
mod tests {
    // Not `super::*`: the gpui glob import brings its own `test` attribute.
    use super::{NextStep, agents_own_words, is_server, next_step};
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
    fn the_field_tells_a_server_from_an_app_to_look_for() {
        for server in [
            "https://mcp.example.com/mcp",
            "npx -y @modelcontextprotocol/server-filesystem ~/Docs",
            "$ claude mcp add --transport http linear https://mcp.linear.app/mcp",
            "/opt/homebrew/bin/mcp-server",
            "TOKEN=abc my-server",
            "my-server --port 3000",
            "{\"mcpServers\": {}}",
        ] {
            assert!(is_server(server), "{server}");
        }
        for app in [
            "",
            "  ",
            "linear",
            "google drive",
            "node",
            "docker",
            "app store",
        ] {
            assert!(!is_server(app), "{app}");
        }
    }

    #[test]
    fn what_agents_load_themselves_reads_as_one_line() {
        let names = |n: usize| vec![String::from("x"); n];
        let both = [("Claude Code", names(6)), ("Codex", names(2))];
        assert_eq!(
            agents_own_words(&both, 3),
            "6 servers in Claude Code, 2 in Codex"
        );
        assert_eq!(
            agents_own_words(&[("Codex", names(1))], 0),
            "1 server in Codex"
        );
        assert_eq!(agents_own_words(&[], 1), "1 plugin in Claude Code");
    }

    /// The status in its English words.
    fn server_status(
        m: &McpServerConfig,
        check: Option<&McpCheck>,
        sign_in: Option<&McpSignIn>,
    ) -> (Tone, String, Option<String>) {
        let (tone, words, more) = super::server_status(m, check, sign_in);
        (tone, words.into(), more.map(String::from))
    }

    #[test]
    fn a_servers_status_says_where_its_sign_in_stands() {
        let mut m = linear();
        let needs = McpCheck::NeedsSignIn("Needs a sign-in or a token.".into());
        // Just added: the next step is to sign in, before any check has said so.
        assert_eq!(next_step(&m, None, None), NextStep::SignIn);
        assert_eq!(next_step(&m, Some(&needs), None), NextStep::SignIn);
        // As its check leaves it.
        assert!(m.found_open(false));
        assert_eq!(
            server_status(&m, Some(&needs), None),
            (
                Tone::NeedsYou,
                "Not signed in yet".into(),
                Some("Agents get it once you sign in.".into())
            )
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
                Some("as pat@example.com · 3 tools, 1 off".into())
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
            Some("3 tools, 1 off")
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
            (Tone::Good, "Connected".into(), Some("1 tool".into()))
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
            (Tone::Quiet, "Off".into(), Some("1 tool".into()))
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
