//! Settings › Connections: the other apps and MCP servers agents are handed, in one list. Every
//! one that's connected is a row of the same shape (`SettingsView::integration`): its mark, its
//! name, one status line (`SettingsView::status_line`), its next step, Details and its switch.
//! What isn't there yet is a tile under "Add a connection" (`mcp_servers.rs`).
//!
//! Three apps Trek connects itself (`OwnApp`), each with a sheet of its own. Paper's desktop app
//! has a local MCP server Trek finds by the app and by what the server says of itself
//! (`trek_core::paper`); its sheet walks through connecting it, after Paper's own "Connect your
//! agent". Figma's desktop app has a local server too; its remote server signs in only clients
//! in Figma's MCP catalog, which Trek isn't (and must never pose as), so Trek sets that up
//! through Claude Code and Codex, which are. App Store Connect is in `app_store_connect.rs`.

use super::SettingsView;
use crate::palette;
use crate::paper::Status as PaperStatus;
use crate::scale::{radius, text};
use crate::ui;
use crate::ui::Tip as _;
use crate::workspace::WorkspaceEvent;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{
    ActiveTheme as _, Icon, IconName, Sizable as _, StyledExt as _, WindowExt as _, h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use trek_core::AgentId;
use trek_core::paper::Paper;
use trek_core::settings::{FIGMA_DESKTOP_SERVER, FIGMA_DESKTOP_URL};
use trek_i18n::t;

/// An app Trek connects itself, with a sheet of its own, beside the listed MCP servers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum OwnApp {
    Figma,
    Paper,
    AppStoreConnect,
}

impl OwnApp {
    const ALL: [OwnApp; 3] = [OwnApp::Figma, OwnApp::Paper, OwnApp::AppStoreConnect];

    /// The ones this computer can have: asc-mcp is a Swift program for the Mac.
    fn offered() -> impl Iterator<Item = OwnApp> {
        Self::ALL
            .into_iter()
            .filter(|a| cfg!(target_os = "macos") || *a != OwnApp::AppStoreConnect)
    }

    fn name(self) -> &'static str {
        match self {
            OwnApp::Figma => "Figma",
            OwnApp::Paper => "Paper",
            OwnApp::AppStoreConnect => "App Store Connect",
        }
    }

    fn key(self) -> &'static str {
        match self {
            OwnApp::Figma => "figma",
            OwnApp::Paper => "paper",
            OwnApp::AppStoreConnect => "asc",
        }
    }

    /// What agents do with it, for its tile's tip and its sheet.
    pub(super) fn about(self) -> String {
        match self {
            OwnApp::Figma => t!("connect-figma-about"),
            OwnApp::Paper => t!("connect-paper-about"),
            OwnApp::AppStoreConnect => t!("asc-app-about"),
        }
    }

    /// The ones a search in Connections' field names.
    pub(super) fn matching(query: &str) -> Vec<OwnApp> {
        let q = query.trim().to_lowercase();
        if q.is_empty() {
            return vec![];
        }
        let also = |app: OwnApp| match app {
            OwnApp::AppStoreConnect => "app store connect testflight apple",
            OwnApp::Figma => "figma design",
            OwnApp::Paper => "paper design",
        };
        Self::offered()
            .filter(|a| also(*a).split(' ').any(|w| w.starts_with(&q)) || also(*a).contains(&q))
            .collect()
    }
}

/// Figma's one status line, from its desktop app's server (`on`: Trek hands it to agents;
/// `running`: it answers, `None` while that's asked) and the agents signed in to its remote one.
fn figma_status(
    on: bool,
    running: Option<bool>,
    agents: &[&'static str],
) -> (Tone, String, Option<String>) {
    let through = match agents {
        [] => None,
        [one] => Some(t!("connect-figma-in", one = *one)),
        [one, two, ..] => Some(t!("connect-figma-in-both", one = *one, two = *two)),
    };
    match (on, running, through) {
        (true, Some(true), through) => (
            Tone::Good,
            t!("connections-connected"),
            Some(match through {
                Some(through) => t!("connect-figma-app-and", through = through),
                None => t!("connect-figma-app"),
            }),
        ),
        (_, _, Some(through)) => (Tone::Good, through, None),
        (true, Some(false), None) => (
            Tone::Quiet,
            t!("connections-not-open"),
            Some(t!("connect-figma-open-file")),
        ),
        (_, None, None) => (Tone::Quiet, t!("connections-checking"), None),
        (false, _, None) => (Tone::Quiet, t!("settings-off"), None),
    }
}

/// How an integration stands, for the dot on its status line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tone {
    /// Working: agents get it.
    Good,
    /// Not in use, or not known yet: off, not open, not installed, being checked.
    Quiet,
    /// Something is wrong, and the words say what.
    Bad,
    /// Waiting on the user (a sign-in, a token): ember, the colour of what needs them.
    NeedsYou,
}

/// The prompts Paper's sheet offers for a first try (Paper's own).
fn paper_prompts() -> [String; 3] {
    [
        t!("connect-paper-prompt-frame"),
        t!("connect-paper-prompt-tokens"),
        t!("connect-paper-prompt-card"),
    ]
}

/// Paper's status line: its state in a word or two, then what's known of it. `replaced`: a
/// server of the user's own is on by Paper's name, and sessions get that one.
pub(super) fn paper_status(
    status: Option<&PaperStatus>,
    on: bool,
    replaced: bool,
) -> (Tone, String, Option<String>) {
    let Some(status) = status else {
        return (Tone::Quiet, t!("connections-checking"), None);
    };
    if replaced && on {
        return (
            Tone::Quiet,
            t!("connect-paper-replaced"),
            Some(t!("connect-paper-replaced-note")),
        );
    }
    match status.found {
        Paper::NotInstalled => (Tone::Quiet, t!("connections-not-installed"), None),
        Paper::Closed => (
            Tone::Quiet,
            t!("connections-not-open"),
            Some(t!("connect-paper-open-file")),
        ),
        Paper::Foreign => (
            Tone::Bad,
            t!("connect-paper-port-taken"),
            Some(t!("connect-paper-foreign", url = trek_core::paper::URL)),
        ),
        Paper::Running if !on => (
            Tone::Quiet,
            t!("settings-off"),
            Some(t!("connect-paper-is-open")),
        ),
        Paper::Running => {
            let mut known: Vec<String> = vec![];
            known.extend(status.file.clone());
            match status.tools.len() {
                0 => {}
                n => known.push(t!("mcp-tools", count = n)),
            }
            known.extend(status.version.as_ref().map(|v| format!("Paper {v}")));
            // Its server answered, but not all the way: say so rather than a bare "Connected".
            if let Some(why) = &status.problem {
                known.push(why.clone());
            }
            (
                Tone::Good,
                t!("connections-connected"),
                (!known.is_empty()).then(|| known.join(" · ")),
            )
        }
    }
}

/// Paper's tools as its sheet lists them: those that only read, then those that change the file.
pub(super) fn paper_tools(status: &PaperStatus) -> Option<(String, String)> {
    if status.tools.is_empty() {
        return None;
    }
    let names = |reads: bool| {
        status
            .tools
            .iter()
            .filter(|t| t.reads == reads)
            .map(|t| t.name.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    };
    Some((names(true), names(false)))
}

/// Figma's remote MCP server.
pub(super) const FIGMA_REMOTE_URL: &str = trek_core::settings::FIGMA_REMOTE_URL;

/// Whether an agent has Figma's remote server set up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum FigmaLink {
    Connected,
    NotConnected,
    NotInstalled,
}

/// Claude Code's and Codex's link to Figma's remote server, from the MCP servers each loads
/// (`integrations::agent_mcp_servers`) and Claude Code's plugins (Figma's plugin brings the
/// server with it). A server counts if it's named `figma` (what Connect adds) or `figma-…`,
/// except a desktop one. `installed` says whether an agent's CLI is on this Mac.
pub(super) fn figma_links(
    agent_mcp: &[(&'static str, Vec<String>)],
    plugins: &[String],
    installed: impl Fn(&AgentId) -> bool,
) -> Vec<(AgentId, FigmaLink)> {
    let remote = |n: &String| {
        let n = n.to_ascii_lowercase();
        (n == "figma" || n.starts_with("figma-") || n.starts_with("figma_"))
            && !n.contains("desktop")
            && !n.contains("dev-mode")
    };
    [
        (AgentId::ClaudeCode, "Claude Code"),
        (AgentId::Codex, "Codex"),
    ]
    .into_iter()
    .map(|(agent, label)| {
        let listed = agent_mcp
            .iter()
            .any(|(a, names)| *a == label && names.iter().any(remote));
        let plugin = agent == AgentId::ClaudeCode
            && plugins.iter().any(|p| {
                p.split('@')
                    .next()
                    .is_some_and(|n| n.eq_ignore_ascii_case("figma"))
            });
        let link = if listed || plugin {
            FigmaLink::Connected
        } else if installed(&agent) {
            FigmaLink::NotConnected
        } else {
            FigmaLink::NotInstalled
        };
        (agent, link)
    })
    .collect()
}

/// What Connect runs in Trek's terminal for `agent`: the agent's own command to add Figma's
/// remote server (the sign-in is the agent's, in its own way).
pub(super) fn connect_command(agent: &AgentId) -> Option<String> {
    match agent {
        AgentId::ClaudeCode => Some(format!(
            "claude mcp add --scope user --transport http figma {FIGMA_REMOTE_URL}"
        )),
        AgentId::Codex => Some(format!(
            "codex mcp add figma --url {FIGMA_REMOTE_URL} && codex mcp login figma"
        )),
        _ => None,
    }
}

/// Figma's own plugin for Claude Code: the remote server plus Figma's skills.
const CLAUDE_PLUGIN: &str = "claude plugin install figma@claude-plugins-official";

/// Whether the Figma desktop app's MCP server answers, asked as an agent would open (an MCP
/// `initialize`): any HTTP answer means it's up. Runs on Trek's tokio runtime; the answer
/// comes back over the channel.
fn check_figma_desktop() -> async_channel::Receiver<bool> {
    let (tx, rx) = async_channel::bounded(1);
    trek_core::runtime().spawn(async move {
        let hello = serde_json::json!({
            "jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": { "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "trek", "version": env!("CARGO_PKG_VERSION") } },
        });
        let running = match reqwest::Client::builder().timeout(std::time::Duration::from_secs(3)).no_proxy().build() {
            Ok(client) => client.post(FIGMA_DESKTOP_URL).header("Accept", "application/json, text/event-stream").json(&hello).send().await.is_ok(),
            Err(_) => false,
        };
        let _ = tx.send(running).await;
    });
    rx
}

impl SettingsView {
    /// The one status line every integration's row has: a dot, its state in a word or two, then
    /// what else is known, quieter. `id` is the line's, for tests and the live check.
    pub(super) fn status_line(
        id: impl Into<SharedString>,
        tone: Tone,
        words: impl Into<SharedString>,
        detail: Option<String>,
        cx: &App,
    ) -> AnyElement {
        let words: SharedString = words.into();
        #[cfg(any(test, feature = "test-support"))]
        {
            super::shown::text(&words);
            if let Some(detail) = &detail {
                super::shown::text(detail);
            }
        }
        let muted = cx.theme().muted_foreground;
        let dot = match tone {
            Tone::Good => palette::emerald(cx),
            Tone::Quiet => muted.opacity(0.5),
            Tone::Bad => palette::red(cx),
            Tone::NeedsYou => palette::ember(cx),
        };
        let line = h_flex()
            .id(id.into())
            .test_support()
            .max_w(px(460.))
            .items_start()
            .gap(px(6.))
            .pt(px(2.))
            .text_size(px(text::BODY))
            .line_height(relative(1.5))
            .child(
                div()
                    .flex_none()
                    .mt(px(7.)) // scale: ok, centres the dot on its first line
                    .size(px(6.))
                    .rounded_full()
                    .bg(dot),
            );
        let state = div()
            .flex_none()
            .when(tone == Tone::Quiet, |el| el.text_color(muted))
            .child(words);
        let Some(detail) = detail else {
            return line.child(state).into_any_element();
        };
        let all: SharedString = detail.into();
        let detail = div().text_color(muted).child(all.clone());
        // What's connected lists what it has, on one line (all of it in the tip); what isn't says
        // what to do in full, below its state where there's no room beside it.
        let words = h_flex().flex_1().min_w_0().items_start().gap_x(px(6.));
        let words = if tone == Tone::Good {
            words.child(state).child(
                detail
                    .min_w_0()
                    .text_ellipsis()
                    .whitespace_nowrap()
                    .overflow_hidden(),
            )
        } else {
            words
                .flex_wrap()
                .child(state)
                .child(detail.min_w_0().flex_1().flex_basis(px(170.)))
        };
        line.w_full().child(words).tip(all).into_any_element()
    }

    /// A row's mark: a logo or an icon in a tile of one size, so every row's words line up.
    pub(super) fn mark(inner: impl IntoElement, filled: bool, cx: &App) -> AnyElement {
        div()
            .flex_none()
            .size(px(28.))
            .mt(px(2.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(crate::fluent::control(radius::CONTROL)))
            .overflow_hidden()
            .when(!filled, |el| el.bg(cx.theme().foreground.opacity(0.06)))
            .child(inner)
            .into_any_element()
    }

    /// A picture that is the whole of a row's mark (an app icon), its corners rounded like the
    /// tile's: the tile clips to a square.
    pub(super) fn picture_mark(path: impl Into<SharedString>, cx: &App) -> AnyElement {
        let picture = img(path.into())
            .size(px(28.))
            .flex_none()
            .rounded(px(crate::fluent::control(radius::CONTROL)));
        Self::mark(picture, true, cx)
    }

    /// An app's logo as a row's mark. `filled`: the picture is the whole tile (an app icon).
    pub(super) fn logo_mark(name: &str, filled: bool, cx: &App) -> AnyElement {
        let path = ui::logo_file(cx.theme().mode.is_dark(), name);
        if filled {
            return Self::picture_mark(path, cx);
        }
        Self::mark(
            img(SharedString::from(path)).size(px(16.)).flex_none(),
            false,
            cx,
        )
    }

    /// An icon as a row's mark, for what has no logo (an MCP server of the user's).
    pub(super) fn icon_mark(icon: impl Into<Icon>, cx: &App) -> AnyElement {
        let icon: Icon = icon.into();
        Self::mark(
            icon.size(px(14.)).text_color(cx.theme().muted_foreground),
            false,
            cx,
        )
    }

    /// One integration's row: its mark, its name, what agents do with it, its status line, and
    /// its next step (then its switch) at the end.
    pub(super) fn integration(
        mark: AnyElement,
        name: impl IntoElement + 'static,
        about: impl Into<SharedString>,
        status: AnyElement,
        controls: impl IntoElement,
        cx: &App,
    ) -> AnyElement {
        let about: SharedString = about.into();
        #[cfg(any(test, feature = "test-support"))]
        super::shown::title_and(&name, &about);
        h_flex()
            .w_full()
            .min_h(px(52.))
            // A longer row reads from its top; one of a name and its state sits level.
            .when(!about.is_empty(), |el| el.items_start())
            .gap(px(12.))
            .py(px(12.))
            .child(mark)
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(2.))
                    .child(div().text_size(px(text::BODY)).font_medium().child(name))
                    .when(!about.is_empty(), |el| {
                        el.child(
                            div()
                                .max_w(px(460.))
                                .text_size(px(text::BODY))
                                .line_height(relative(1.5))
                                .text_color(cx.theme().muted_foreground)
                                .child(about),
                        )
                    })
                    .child(status),
            )
            .child(h_flex().flex_none().min_h(px(28.)).gap_2().child(controls))
            .into_any_element()
    }

    /// A row with a mark that isn't about a connection's state: its name and one line.
    pub(super) fn plain_row(
        id: impl Into<ElementId>,
        mark: AnyElement,
        name: impl Into<SharedString>,
        about: impl Into<SharedString>,
        controls: impl IntoElement,
        cx: &App,
    ) -> AnyElement {
        let (name, about): (SharedString, SharedString) = (name.into(), about.into());
        #[cfg(any(test, feature = "test-support"))]
        super::shown::title_and(&name, &about);
        h_flex()
            .id(id.into())
            .test_support()
            .role(Role::Group)
            .aria_label(name.clone())
            .w_full()
            .min_h(px(52.))
            .gap(px(12.))
            .py(px(12.))
            .child(mark)
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(2.))
                    .child(div().text_size(px(text::BODY)).font_medium().child(name))
                    .when(!about.is_empty(), |el| {
                        el.child(
                            div()
                                .max_w(px(460.))
                                .text_size(px(text::BODY))
                                .line_height(relative(1.5))
                                .text_color(cx.theme().muted_foreground)
                                .child(about),
                        )
                    }),
            )
            .child(div().flex_none().child(controls))
            .into_any_element()
    }

    /// Ask whether Figma's desktop server is up, unless that's known or being asked.
    pub(super) fn probe_figma_desktop(&mut self, cx: &mut Context<Self>) {
        let p = &mut self.figma_desktop;
        if p.fresh || p.task.is_some() {
            return;
        }
        let answer = check_figma_desktop();
        p.task = Some(cx.spawn(async move |this, cx| {
            let running = answer.recv().await.unwrap_or(false);
            let _ = this.update(cx, |this, cx| {
                let p = &mut this.figma_desktop;
                p.value = Some(running);
                p.fresh = true;
                p.task = None;
                cx.notify();
            });
        }));
    }

    /// Read Paper's state (its app, its server, the file open, its tools), unless that's fresh
    /// or being read. While the page or its sheet shows, it's read again every few seconds: a
    /// Paper opened or closed meanwhile shows without a click.
    pub(super) fn probe_paper(&mut self, cx: &mut Context<Self>) {
        if self.paper_watch.is_none() && crate::paper::reachable() {
            self.paper_watch = Some(cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor()
                        .timer(std::time::Duration::from_secs(3))
                        .await;
                    let showing = this.update(cx, |this, cx| {
                        let showing = this.paper_sheet
                            || this.page(cx) == crate::workspace::SettingsPage::Connections
                                && matches!(
                                    this.workspace.read(cx).route,
                                    crate::workspace::Route::Settings(_)
                                );
                        if showing {
                            this.paper.invalidate();
                            this.probe_paper(cx);
                        } else {
                            this.paper_watch = None;
                        }
                        showing
                    });
                    if !matches!(showing, Ok(true)) {
                        break;
                    }
                }
            }));
        }
        let p = &mut self.paper;
        if p.fresh || p.task.is_some() {
            return;
        }
        let (tx, rx) = async_channel::bounded(1);
        trek_core::runtime().spawn(async move {
            let _ = tx.send(crate::paper::status().await).await;
        });
        p.task = Some(cx.spawn(async move |this, cx| {
            let Ok(status) = rx.recv().await else { return };
            let _ = this.update(cx, |this, cx| {
                let p = &mut this.paper;
                let changed = p.value.as_ref() != Some(&status);
                p.value = Some(status);
                p.fresh = true;
                p.task = None;
                if changed {
                    cx.notify();
                }
            });
        }));
    }

    /// Open Paper, then look for it again until it answers (it takes a moment to start).
    fn open_paper(&mut self, cx: &mut Context<Self>) {
        if let Err(e) = trek_core::paper::open() {
            self.workspace.update(cx, |_, cx| {
                cx.emit(WorkspaceEvent::Toast {
                    message: t!("connect-paper-not-opened", error = e.shown()),
                    undo: None,
                })
            });
            return;
        }
        trek_core::paper::look_again();
        self.paper.invalidate();
        self.probe_paper(cx);
        cx.notify();
    }

    /// Paper's next step, as a button: get it, or open it. Nothing once it's connected.
    /// `main`: it's the one thing to do next where it's drawn (a step of the sheet), so it's
    /// the main button there; on the page it's a row's action like any other.
    fn paper_step(
        view: &Entity<Self>,
        id: &'static str,
        found: Option<Paper>,
        main: bool,
    ) -> Option<Button> {
        let kind = |b: Button| if main { b.primary() } else { b.outline() };
        match found? {
            Paper::NotInstalled => Some(
                kind(Button::new(id).small())
                    .icon(crate::assets::Lucide::Download)
                    .label(t!("connect-paper-get"))
                    .on_click(|_, _, cx| cx.open_url(trek_core::paper::DOWNLOAD)),
            ),
            Paper::Closed => Some({
                let view = view.clone();
                kind(Button::new(id).small())
                    .label(t!("connect-paper-open"))
                    .on_click(move |_, _, cx| view.update(cx, |this, cx| this.open_paper(cx)))
            }),
            Paper::Foreign | Paper::Running => None,
        }
    }

    /// Paper's row: its state, its next step and its switch. Details opens the sheet.
    fn paper_row(&self, on: bool, cx: &mut Context<Self>) -> AnyElement {
        let status = self.paper.value.as_ref();
        let found = status.map(|s| s.found);
        let replaced = crate::workspace::paper_replaced(&self.workspace.read(cx).settings.tools);
        let (tone, words, detail) = paper_status(status, on, replaced);
        let view = cx.entity();
        let controls = h_flex()
            .gap_1()
            .children(
                Self::paper_step(&view, "paper-step", found, false)
                    .map(|step| div().pr_1().child(step)),
            )
            .child(
                Button::new("paper-setup")
                    .small()
                    .ghost()
                    .label(t!("connections-details"))
                    .on_click(cx.listener(|this, _, window, cx| this.open_paper_sheet(window, cx))),
            )
            // Nothing to switch before Paper is on this computer.
            .when(found.is_some_and(|f| f != Paper::NotInstalled), |el| {
                el.child(
                    div()
                        .pl_1()
                        .child(self.switch("paper", on, |s, v| s.tools.paper = v)),
                )
            });
        Self::integration(
            Self::logo_mark("paper", true, cx),
            "Paper",
            "",
            Self::status_line("paper-status", tone, words, detail, cx),
            controls,
            cx,
        )
    }

    /// The sheet that connects Paper: its steps, each checked once done, prompts to try, what
    /// its server offers, and how to add it to an agent by hand.
    pub(super) fn open_paper_sheet(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.paper_sheet = true;
        self.paper.invalidate();
        self.probe_paper(cx);
        let view = cx.entity();
        window.open_dialog(cx, move |dialog, _, cx| {
            let done = view.clone();
            // One main button at a time: a step still to do is it, and Done once none is.
            let found = view.read(cx).paper.value.as_ref().map(|s| s.found);
            let step_left = matches!(found, Some(Paper::NotInstalled | Paper::Closed));
            dialog
                .title(t!("managers-connect-title", name = "Paper"))
                .w(px(560.))
                .on_close({
                    let view = view.clone();
                    move |_, _, cx| view.update(cx, |this, _| this.paper_sheet = false)
                })
                .child(Self::paper_sheet(&view, cx))
                .footer(
                    gpui_kit::component::dialog::DialogFooter::new()
                        .gap_2()
                        .child(
                            Button::new("paper-learn")
                                .small()
                                .ghost()
                                .label(t!("connections-learn-more"))
                                .on_click(|_, _, cx| cx.open_url(trek_core::paper::DOCS)),
                        )
                        .child(
                            Button::new("paper-done")
                                .small()
                                .map(|b| if step_left { b.outline() } else { b.primary() })
                                .label(t!("usage-picked"))
                                .on_click(move |_, window, cx| {
                                    done.update(cx, |this, _| this.paper_sheet = false);
                                    window.close_dialog(cx);
                                }),
                        ),
                )
        });
    }

    /// One numbered step of a connect sheet: a check once it's done, its words, and what to
    /// press to do it.
    pub(super) fn step(
        n: usize,
        done: bool,
        title: impl Into<SharedString>,
        detail: impl Into<SharedString>,
        action: Option<AnyElement>,
        cx: &App,
    ) -> AnyElement {
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        let (title, detail): (SharedString, SharedString) = (title.into(), detail.into());
        #[cfg(any(test, feature = "test-support"))]
        {
            super::shown::text(&title);
            super::shown::text(&detail);
        }
        let badge = div()
            .id(SharedString::from(format!(
                "connect-step-{n}-{}",
                if done { "done" } else { "todo" }
            )))
            .test_support()
            .flex_none()
            .size(px(20.))
            .mt(px(2.))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .text_size(px(text::META))
            .map(|el| {
                if done {
                    el.bg(palette::emerald(cx)).child(
                        Icon::new(crate::assets::Lucide::Check)
                            .size(px(12.))
                            .text_color(theme.background),
                    )
                } else {
                    el.border_1()
                        .border_color(theme.foreground.opacity(0.22))
                        .text_color(muted)
                        .child(n.to_string())
                }
            });
        h_flex()
            .w_full()
            .items_start()
            .gap(px(12.))
            .child(badge)
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(2.))
                    .child(div().text_size(px(text::BODY)).font_medium().child(title))
                    .when(!detail.is_empty(), |el| {
                        el.child(
                            div()
                                .text_size(px(text::LABEL))
                                .line_height(relative(1.5))
                                .text_color(muted)
                                .child(detail),
                        )
                    }),
            )
            .children(action.map(|a| div().flex_none().child(a)))
            .into_any_element()
    }

    /// What Paper's sheet shows, drawn from the view's last read of Paper each time.
    fn paper_sheet(view: &Entity<Self>, cx: &mut App) -> AnyElement {
        let this = view.read(cx);
        let status = this.paper.value.clone();
        let on = this.workspace.read(cx).settings.tools.paper;
        let replaced = crate::workspace::paper_replaced(&this.workspace.read(cx).settings.tools);
        let by_hand = this.paper_by_hand;
        let workspace = this.workspace.clone();
        let found = status.as_ref().map(|s| s.found);
        let installed = found.is_some_and(|f| f != Paper::NotInstalled);
        let open = found == Some(Paper::Running);
        let (tone, words, detail) = paper_status(status.as_ref(), on, replaced);
        let theme = cx.theme().clone();
        let muted = theme.muted_foreground;
        let hair = theme.foreground.opacity(0.08);

        let file = status.as_ref().and_then(|s| s.file.clone());
        let switch = {
            let workspace = workspace.clone();
            Switch::new("paper-sheet-switch")
                .checked(on)
                .on_click(move |v: &bool, _, cx| {
                    let v = *v;
                    workspace.update(cx, |ws, cx| {
                        ws.settings.tools.paper = v;
                        ws.save_settings(cx);
                    })
                })
        };
        let prompts = paper_prompts().into_iter().enumerate().map(|(n, prompt)| {
            let copied = prompt.clone();
            let workspace = workspace.clone();
            let view = view.clone();
            h_flex()
                .w_full()
                .gap(px(8.))
                .pl(px(12.))
                .pr(px(6.))
                .py(px(6.))
                .rounded(px(crate::fluent::control(radius::BUTTON)))
                .bg(theme.foreground.opacity(0.04))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(px(text::BODY))
                        .child(prompt.clone()),
                )
                .child(
                    ui::icon_button(
                        SharedString::from(format!("paper-prompt-copy-{n}")),
                        IconName::Copy,
                        t!("connections-copy"),
                    )
                    .on_click(move |_, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(copied.clone()))
                    }),
                )
                .child(
                    Button::new(SharedString::from(format!("paper-prompt-{n}")))
                        .small()
                        .outline()
                        .label(t!("connect-paper-try"))
                        .tooltip(t!("connect-paper-try-tip"))
                        .on_click(move |_, window, cx| {
                            view.update(cx, |this, _| this.paper_sheet = false);
                            window.close_dialog(cx);
                            workspace.update(cx, |ws, cx| {
                                ws.new_thread(cx);
                                cx.emit(WorkspaceEvent::InsertIntoComposer(prompt.clone()));
                            });
                        }),
                )
        });
        let tools = status.as_ref().and_then(paper_tools);
        let count = status.as_ref().map_or(0, |s| s.tools.len());
        let listed = |label: String, names: String| {
            v_flex()
                .gap(px(2.))
                .child(div().text_size(px(text::LABEL)).child(label))
                .child(
                    div()
                        .text_size(px(text::LABEL))
                        .line_height(relative(1.5))
                        .text_color(muted)
                        .child(names),
                )
        };
        v_flex()
            .id("paper-sheet")
            .test_support()
            .w_full()
            .gap(px(16.))
            .child(
                h_flex()
                    .gap(px(12.))
                    .child(Self::logo_mark("paper", true, cx))
                    .child(
                        v_flex()
                            .min_w_0()
                            .child(
                                div()
                                    .text_size(px(text::BODY))
                                    .text_color(muted)
                                    .child(t!("connect-paper-server")),
                            )
                            .child(Self::status_line(
                                "paper-sheet-status",
                                tone,
                                words,
                                detail,
                                cx,
                            )),
                    ),
            )
            .child(
                v_flex()
                    .gap(px(12.))
                    .child(Self::step(
                        1,
                        installed,
                        t!("connect-paper-step-install"),
                        if installed {
                            t!("connect-paper-step-installed")
                        } else {
                            t!("connect-paper-step-download")
                        },
                        Self::paper_step(
                            view,
                            "paper-sheet-get",
                            found.filter(|f| *f == Paper::NotInstalled),
                            true,
                        )
                        .map(IntoElement::into_any_element),
                        cx,
                    ))
                    .child(Self::step(
                        2,
                        open,
                        t!("connect-paper-step-file"),
                        match (&file, open) {
                            (Some(file), true) => t!("connect-paper-file-open", file = file),
                            (None, true) => t!("connect-paper-step-open"),
                            _ => t!("connect-paper-step-start"),
                        },
                        Self::paper_step(
                            view,
                            "paper-sheet-open",
                            found.filter(|f| *f == Paper::Closed),
                            true,
                        )
                        .map(IntoElement::into_any_element),
                        cx,
                    ))
                    .child(Self::step(
                        3,
                        on && !replaced,
                        t!("connect-paper-step-give"),
                        t!("connect-paper-step-give-note"),
                        Some(switch.into_any_element()),
                        cx,
                    ))
                    .child(Self::step(
                        4,
                        false,
                        t!("connect-paper-step-try"),
                        "",
                        None,
                        cx,
                    ))
                    .child(v_flex().pl(px(32.)).gap(px(6.)).children(prompts)),
            )
            .when_some(tools, |el, (reads, changes)| {
                el.child(
                    v_flex()
                        .id("paper-sheet-tools")
                        .test_support()
                        .gap(px(8.))
                        .pt(px(12.))
                        .border_t_1()
                        .border_color(hair)
                        .child(
                            div()
                                .text_size(px(text::BODY))
                                .font_medium()
                                .child(t!("connect-paper-can-do", count = count)),
                        )
                        .when(!reads.is_empty(), |el| {
                            el.child(listed(t!("connect-paper-reads"), reads))
                        })
                        .when(!changes.is_empty(), |el| {
                            el.child(listed(t!("connect-paper-changes"), changes))
                        }),
                )
            })
            .child(
                v_flex()
                    .gap(px(8.))
                    .pt(px(12.))
                    .border_t_1()
                    .border_color(hair)
                    .child(
                        h_flex().child(
                            Button::new("paper-by-hand")
                                .small()
                                .ghost()
                                .icon(if by_hand {
                                    IconName::ChevronDown
                                } else {
                                    IconName::ChevronRight
                                })
                                .label(t!("connect-paper-by-hand"))
                                .on_click({
                                    let view = view.clone();
                                    move |_, _, cx| {
                                        view.update(cx, |this, cx| {
                                            this.paper_by_hand = !this.paper_by_hand;
                                            cx.notify();
                                        })
                                    }
                                }),
                        ),
                    )
                    .when(by_hand, |el| {
                        el.child(
                            v_flex()
                                .id("paper-by-hand-body")
                                .test_support()
                                .gap(px(6.))
                                .pl(px(8.))
                                .child(
                                    div()
                                        .text_size(px(text::LABEL))
                                        .line_height(relative(1.5))
                                        .text_color(muted)
                                        .child(t!("connect-paper-by-hand-note")),
                                )
                                .child(
                                    h_flex()
                                        .gap(px(6.))
                                        .child(
                                            div()
                                                .px(px(8.))
                                                .py(px(4.))
                                                .rounded(px(crate::fluent::control(
                                                    radius::CONTROL,
                                                )))
                                                .bg(theme.foreground.opacity(0.05))
                                                .font_family(theme.mono_font_family.clone())
                                                .text_size(px(text::LABEL))
                                                .child(trek_core::paper::URL),
                                        )
                                        .child(
                                            ui::icon_button(
                                                "paper-url-copy",
                                                IconName::Copy,
                                                t!("connections-copy"),
                                            )
                                            .on_click(
                                                |_, _, cx| {
                                                    cx.write_to_clipboard(
                                                        ClipboardItem::new_string(
                                                            trek_core::paper::URL.to_string(),
                                                        ),
                                                    )
                                                },
                                            ),
                                        ),
                                ),
                        )
                    }),
            )
            .into_any_element()
    }

    /// The agents signed in to Figma's remote server, once that's been read.
    fn figma_agents(&self) -> Option<Vec<&'static str>> {
        let links = &self.tools.value.as_ref()?.figma;
        Some(
            links
                .iter()
                .filter(|(_, l)| *l == FigmaLink::Connected)
                .map(|(a, _)| match a {
                    AgentId::ClaudeCode => "Claude Code",
                    _ => "Codex",
                })
                .collect(),
        )
    }

    /// Figma's row, however it's connected: through its desktop app, through the agents that
    /// may sign in to it, or both. Details opens the sheet with each.
    fn figma_row(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let on = self.workspace.read(cx).settings.tools.figma_desktop;
        let running = self.figma_desktop.value;
        let agents = self.figma_agents().unwrap_or_default();
        let (tone, words, detail) = figma_status(on, running, &agents);
        // The switch is Trek's own hand-off, of the desktop app's server: what an agent signed
        // in to by itself is that agent's.
        let switches = on || running == Some(true) || agents.is_empty();
        let controls = h_flex()
            .gap_1()
            .child(
                Button::new("figma-setup")
                    .small()
                    .ghost()
                    .label(t!("connections-details"))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.open_own_app(OwnApp::Figma, window, cx)
                    })),
            )
            .when(switches, |el| {
                el.child(
                    div()
                        .pl_1()
                        .child(self.switch("figma-on", on, |s, v| s.tools.figma_desktop = v)),
                )
            });
        Self::integration(
            Self::logo_mark("figma", false, cx),
            "Figma",
            "",
            Self::status_line("figma-status", tone, words, detail, cx),
            controls,
            cx,
        )
    }

    /// The two ways to Figma, for its sheet: its desktop app's server, then its remote server
    /// through each agent that may sign in to it.
    fn figma_ways(&mut self, cx: &mut Context<Self>) -> (AnyElement, Vec<AnyElement>) {
        let on = self.workspace.read(cx).settings.tools.figma_desktop;
        let running = self.figma_desktop.value;
        let checking = self.figma_desktop.loading();
        let (tone, words, detail): (Tone, String, Option<String>) = match running {
            None => (Tone::Quiet, t!("connections-checking"), None),
            Some(true) if on => (
                Tone::Good,
                t!("connections-connected"),
                Some(t!("connect-figma-server", server = FIGMA_DESKTOP_SERVER)),
            ),
            Some(true) => (
                Tone::Quiet,
                t!("settings-off"),
                Some(t!("connect-figma-running")),
            ),
            Some(false) => (
                Tone::Quiet,
                t!("connections-not-open"),
                Some(t!("connect-figma-turn-on")),
            ),
        };
        let controls = h_flex()
            .gap_2()
            .when(running == Some(false), |el| {
                el.child(
                    ui::icon_button(
                        "figma-desktop-check",
                        IconName::RefreshCw,
                        t!("connections-check-again"),
                    )
                    .loading(checking)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.figma_desktop.invalidate();
                        this.probe_figma_desktop(cx);
                        cx.notify();
                    })),
                )
            })
            .child(self.switch("figma-desktop", on, |s, v| s.tools.figma_desktop = v));
        let desktop = Self::integration(
            Self::logo_mark("figma", false, cx),
            t!("connect-figma-desktop"),
            t!("connect-figma-desktop-note"),
            Self::status_line("figma-desktop-status", tone, words, detail, cx),
            controls,
            cx,
        );

        let links = self.tools.value.as_ref().map(|p| p.figma.clone());
        let agents = [AgentId::ClaudeCode, AgentId::Codex]
            .into_iter()
            .map(|agent| {
                let link = links
                    .as_ref()
                    .and_then(|l| l.iter().find(|(a, _)| *a == agent).map(|(_, l)| *l));
                let claude = agent == AgentId::ClaudeCode;
                let name = if claude { "Claude Code" } else { "Codex" };
                let about = if claude {
                    t!("connect-figma-claude-note")
                } else {
                    t!("connect-figma-codex-note")
                };
                let (tone, words): (Tone, String) = match link {
                    None => (Tone::Quiet, t!("connections-checking")),
                    // Its server is in the agent's setup; whether it's signed in there is the
                    // agent's to say.
                    Some(FigmaLink::Connected) => {
                        (Tone::Good, t!("connect-figma-set-up", name = name))
                    }
                    Some(FigmaLink::NotConnected) => {
                        (Tone::Quiet, t!("connect-figma-not-connected"))
                    }
                    Some(FigmaLink::NotInstalled) => {
                        (Tone::Quiet, t!("connect-figma-no-agent", name = name))
                    }
                };
                let key = agent.key();
                // Each runs in the terminal, which this sheet would cover.
                let run = |this: &mut Self,
                           command: String,
                           window: &mut Window,
                           cx: &mut Context<Self>| {
                    window.close_dialog(cx);
                    this.workspace.update(cx, |_, cx| {
                        cx.emit(WorkspaceEvent::RunInTerminal { command, cwd: None })
                    });
                    // It's set up once the command has run: the page reads it again when shown.
                    this.tools.invalidate();
                };

                let controls: AnyElement = match link {
                    Some(FigmaLink::NotConnected) => h_flex()
                        .gap_2()
                        .when(claude, |el| {
                            el.child(
                                Button::new("figma-claude-plugin")
                                    .small()
                                    .ghost()
                                    .label(t!("connect-figma-plugin"))
                                    .tooltip(t!("connect-figma-plugin-tip"))
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        run(this, CLAUDE_PLUGIN.into(), window, cx);
                                        crate::toast::push(window, t!("connect-figma-then"), cx);
                                    })),
                            )
                        })
                        .child(
                            Button::new(SharedString::from(format!("figma-connect-{key}")))
                                .small()
                                .outline()
                                .label(t!("connections-connect"))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    let Some(command) = connect_command(&agent) else {
                                        return;
                                    };
                                    run(this, command, window, cx);
                                    if claude {
                                        crate::toast::push(window, t!("connect-figma-then"), cx);
                                    }
                                })),
                        )
                        .into_any_element(),
                    _ => div().into_any_element(),
                };
                let logo = if claude {
                    AgentId::ClaudeCode
                } else {
                    AgentId::Codex
                };
                Self::integration(
                    Self::mark(ui::agent_logo(&logo, px(16.), cx), false, cx),
                    name,
                    about,
                    Self::status_line(
                        SharedString::from(format!("figma-{key}")),
                        tone,
                        words,
                        None,
                        cx,
                    ),
                    controls,
                    cx,
                )
            })
            .collect();
        (desktop, agents)
    }

    /// The sheet that connects Figma, drawn from the view's last read of it each time.
    fn open_figma_sheet(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.figma_desktop.invalidate();
        self.probe_figma_desktop(cx);
        let view = cx.entity();
        window.open_dialog(cx, move |dialog, _, cx| {
            let (desktop, agents) = view.update(cx, |this, cx| this.figma_ways(cx));
            let muted = cx.theme().muted_foreground;
            let title = |words: String| {
                div()
                    .pt(px(16.))
                    .pb(px(4.))
                    .text_size(px(text::TITLE))
                    .font_semibold()
                    .child(words)
            };
            dialog
                .title(t!("managers-connect-title", name = "Figma"))
                .w(px(560.))
                .child(
                    v_flex()
                        .id("figma-sheet")
                        .test_support()
                        .w_full()
                        .child(
                            div()
                                .text_size(px(text::BODY))
                                .text_color(muted)
                                .child(OwnApp::Figma.about()),
                        )
                        .child(title(t!("connect-figma-from-app")))
                        .child(desktop)
                        .child(title(t!("connect-figma-from-account")))
                        .children(agents)
                        .child(
                            div()
                                .pt(px(8.))
                                .text_size(px(text::LABEL))
                                .line_height(relative(1.5))
                                .text_color(muted)
                                .child(t!("connect-figma-seat")),
                        ),
                )
                .footer(
                    gpui_kit::component::dialog::DialogFooter::new().child(
                        Button::new("figma-done")
                            .small()
                            .primary()
                            .label(t!("usage-picked"))
                            .on_click(|_, window, cx| window.close_dialog(cx)),
                    ),
                )
        });
    }

    /// Whether `app` is on this computer or in use; `None` until it's been looked for.
    fn own_app_here(&mut self, app: OwnApp, cx: &mut Context<Self>) -> Option<bool> {
        let here = match app {
            OwnApp::Figma => {
                let on = self.workspace.read(cx).settings.tools.figma_desktop;
                let agents = self.figma_agents();
                if on
                    || self.figma_desktop.value == Some(true)
                    || agents.as_ref().is_some_and(|a| !a.is_empty())
                {
                    Some(true)
                } else {
                    (agents.is_some() && self.figma_desktop.value.is_some()).then_some(false)
                }
            }
            OwnApp::Paper => self
                .paper
                .value
                .as_ref()
                .map(|s| s.found != Paper::NotInstalled),
            OwnApp::AppStoreConnect => self.app_store_connect_here(cx),
        };
        if here == Some(true) {
            self.apps_listed.insert(app);
        }
        // One switched off here stays in its place until the page is left.
        if self.apps_listed.contains(&app) {
            Some(true)
        } else {
            here
        }
    }

    /// Open the sheet that connects `app`.
    pub(super) fn open_own_app(
        &mut self,
        app: OwnApp,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match app {
            OwnApp::Figma => self.open_figma_sheet(window, cx),
            OwnApp::Paper => self.open_paper_sheet(window, cx),
            OwnApp::AppStoreConnect => self.open_app_store_connect_sheet(window, cx),
        }
    }

    /// The tile of an app that isn't connected yet: pressing it opens its sheet.
    pub(super) fn own_app_tile(
        app: OwnApp,
        on_open: impl Fn(&mut Window, &mut App) + 'static,
        cx: &App,
    ) -> AnyElement {
        let corner = px(crate::fluent::control(radius::CONTROL));
        let logo = match app {
            OwnApp::AppStoreConnect => div()
                .size(px(24.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(corner)
                .bg(cx.theme().foreground.opacity(0.06))
                .child(
                    Icon::new(crate::assets::Lucide::Rocket)
                        .size(px(14.))
                        .text_color(cx.theme().muted_foreground),
                ),
            _ => {
                let whole = app == OwnApp::Paper;
                div()
                    .size(px(24.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(corner)
                    .overflow_hidden()
                    .when(!whole, |el| el.bg(cx.theme().foreground.opacity(0.06)))
                    .child(
                        img(ui::logo_file(cx.theme().mode.is_dark(), app.key()))
                            .size(px(if whole { 24. } else { 14. })),
                    )
            }
        }
        .flex_none()
        .into_any_element();
        let on_open = std::rc::Rc::new(on_open);
        let add = ui::icon_button(
            SharedString::from(format!("{}-tile-add", app.key())),
            IconName::Plus,
            t!("managers-connect-title", name = app.name()),
        )
        .on_click({
            let on_open = on_open.clone();
            move |_, window, cx| {
                cx.stop_propagation();
                on_open(window, cx)
            }
        })
        .into_any_element();
        super::marketplace::plain_tile(
            format!("{}-tile", app.key()),
            logo,
            app.name(),
            app.about(),
            add,
            move |window, cx| on_open(window, cx),
            cx,
        )
    }

    /// Settings › Connections: what's connected in one list, what there is to add, payments,
    /// and what agents already have.
    pub(super) fn connections_page(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut rows = vec![];
        let mut to_add = vec![];
        for app in OwnApp::offered() {
            match self.own_app_here(app, cx) {
                Some(true) => rows.push(match app {
                    OwnApp::Figma => self.figma_row(cx),
                    OwnApp::Paper => {
                        let on = self.workspace.read(cx).settings.tools.paper;
                        self.paper_row(on, cx)
                    }
                    OwnApp::AppStoreConnect => self.app_store_connect_row(cx),
                }),
                Some(false) => to_add.push(app),
                None => {}
            }
        }
        rows.extend(self.mcp_server_rows(cx));
        let mut out = vec![];
        let none = rows.is_empty();
        if !none {
            out.push(Self::first_heading(&t!("connections-connected"), cx));
            let servers = self.workspace.read(cx).settings.tools.mcp_servers.clone();
            let mut locked: Vec<String> = servers
                .iter()
                .flat_map(|m| {
                    // A sign-in several connections share is the account's, and said once.
                    let of = match m.sign_in.is_empty() {
                        true => m.name.clone(),
                        false => m.signed_in_as.clone(),
                    };
                    (m.locked_secrets().into_iter()).map(move |n| format!("{of}: {n}"))
                })
                .collect();
            let mut said = std::collections::HashSet::new();
            locked.retain(|l| said.insert(l.clone()));
            out.extend(self.locked_banner(
                "mcp-locked",
                locked,
                move || {
                    for m in &servers {
                        m.unlock_secrets();
                    }
                },
                cx,
            ));
            out.push(ui::group(rows, cx));
        }
        out.extend(self.add_connection_section(none, to_add, cx));
        out.extend(self.payments_section(cx));
        out.extend(self.agents_own_section(cx));
        out
    }
}

#[cfg(test)]
mod tests {
    // Not `super::*`: the gpui glob import brings its own `test` attribute.
    use super::{
        FigmaLink, OwnApp, Tone, connect_command, figma_links, figma_status, paper_status,
        paper_tools,
    };
    use crate::paper::{Status, Tool};
    use trek_core::AgentId;
    use trek_core::paper::Paper;

    #[test]
    fn figma_counts_as_connected_by_its_server_or_claudes_plugin() {
        let installed = |_: &AgentId| true;
        let mcp = vec![
            (
                "Claude Code",
                vec!["github".to_string(), "Figma".to_string()],
            ),
            ("Codex", vec!["figma-desktop".to_string()]),
        ];
        assert_eq!(
            figma_links(&mcp, &[], installed),
            [
                (AgentId::ClaudeCode, FigmaLink::Connected),
                (AgentId::Codex, FigmaLink::NotConnected)
            ]
        );
        let none = vec![("Claude Code", vec![]), ("Codex", vec![])];
        let plugin = ["figma@claude-plugins-official".to_string()];
        assert_eq!(
            figma_links(&none, &plugin, installed)[0].1,
            FigmaLink::Connected,
            "Figma's plugin brings the server"
        );
        assert_eq!(
            figma_links(&none, &[], |a| *a == AgentId::Codex),
            [
                (AgentId::ClaudeCode, FigmaLink::NotInstalled),
                (AgentId::Codex, FigmaLink::NotConnected)
            ]
        );
    }

    #[test]
    fn figma_is_one_line_whichever_way_its_connected() {
        let both = ["Claude Code", "Codex"];
        assert_eq!(
            figma_status(false, Some(false), &both),
            (Tone::Good, "In Claude Code and Codex".into(), None)
        );
        assert_eq!(figma_status(false, None, &both[1..]).1, "In Codex");
        assert_eq!(
            figma_status(true, Some(true), &both[..1]),
            (
                Tone::Good,
                "Connected".into(),
                Some("Its desktop app · In Claude Code".into())
            )
        );
        assert_eq!(figma_status(true, Some(false), &[]).1, "Not open");
        assert_eq!(figma_status(true, None, &[]).1, "Checking…");
        assert_eq!(figma_status(false, Some(true), &[]).1, "Off");
    }

    #[test]
    fn the_field_finds_the_apps_trek_connects_itself() {
        assert_eq!(OwnApp::matching("Figma"), [OwnApp::Figma]);
        assert_eq!(OwnApp::matching(" pap"), [OwnApp::Paper]);
        assert!(OwnApp::matching("").is_empty() && OwnApp::matching("linear").is_empty());
        let mac = cfg!(target_os = "macos");
        assert_eq!(OwnApp::matching("app store").len(), usize::from(mac));
    }

    #[test]
    fn connect_uses_each_agents_own_command() {
        assert_eq!(
            connect_command(&AgentId::ClaudeCode).as_deref(),
            Some("claude mcp add --scope user --transport http figma https://mcp.figma.com/mcp")
        );
        assert_eq!(
            connect_command(&AgentId::Codex).as_deref(),
            Some("codex mcp add figma --url https://mcp.figma.com/mcp && codex mcp login figma")
        );
        assert_eq!(connect_command(&AgentId::OpenCode), None);
    }

    /// Paper's row says one thing at a time: where it stands, then what's known of it.
    #[test]
    fn papers_status_line_says_where_it_stands() {
        assert_eq!(
            paper_status(None, true, false),
            (Tone::Quiet, "Checking…".into(), None)
        );
        let line = |found, on| paper_status(Some(&Status::of(found)), on, false);
        // A server of the user's own by Paper's name is the one sessions get: the row says so.
        assert_eq!(
            paper_status(Some(&Status::of(Paper::Running)), true, true).1,
            "Replaced by your own server"
        );
        assert_eq!(line(Paper::NotInstalled, true).1, "Not installed");
        assert_eq!(line(Paper::Closed, true).1, "Not open");
        assert_eq!(line(Paper::Foreign, true).0, Tone::Bad);
        assert_eq!(line(Paper::Running, false).1, "Off");
        assert_eq!(
            line(Paper::Running, true),
            (Tone::Good, "Connected".into(), None)
        );
        let full = Status {
            version: Some("0.5.19".into()),
            file: Some("Scratchpad".into()),
            tools: vec![
                Tool {
                    name: "get_selection".into(),
                    reads: true,
                },
                Tool {
                    name: "write_html".into(),
                    reads: false,
                },
            ],
            ..Status::of(Paper::Running)
        };
        assert_eq!(
            paper_status(Some(&full), true, false).2.as_deref(),
            Some("Scratchpad · 2 tools · Paper 0.5.19")
        );
        assert_eq!(
            paper_tools(&full),
            Some(("get_selection".into(), "write_html".into()))
        );
        assert_eq!(paper_tools(&Status::of(Paper::Running)), None);
    }
}
