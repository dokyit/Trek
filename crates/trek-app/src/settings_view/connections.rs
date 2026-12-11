//! Settings › Connections: the other apps and MCP servers agents are handed. Every one is a row
//! of the same shape (`SettingsView::integration`): its mark, its name, what agents do with it,
//! one status line (`SettingsView::status_line`) and its next step as the control at its end.
//!
//! Paper comes first: its desktop app has a local MCP server Trek finds by the app and by what
//! the server says of itself (`trek_core::paper`), and its row opens a sheet that walks through
//! connecting it, after Paper's own "Connect your agent". Figma's desktop app has a local server
//! too; its remote server signs in only clients in Figma's MCP catalog, which Trek isn't (and
//! must never pose as), so Trek sets that up through Claude Code and Codex, which are. Below
//! them, the user's own MCP servers and what each agent already loads (`mcp_sections`).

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
pub(super) const PAPER_PROMPTS: [&str; 3] = [
    "Create a basic Hello World frame in Paper",
    "Create 3 color tokens and make a swatch in Paper",
    "Design a pricing card in Paper, then show me the frame",
];

/// Paper's status line: its state in a word or two, then what's known of it. `replaced`: a
/// server of the user's own is on by Paper's name, and sessions get that one.
pub(super) fn paper_status(
    status: Option<&PaperStatus>,
    on: bool,
    replaced: bool,
) -> (Tone, String, Option<String>) {
    let Some(status) = status else {
        return (Tone::Quiet, "Checking…".into(), None);
    };
    if replaced && on {
        return (
            Tone::Quiet,
            "Replaced by your own server".into(),
            Some("An MCP server of yours below is named paper, so sessions get that one".into()),
        );
    }
    match status.found {
        Paper::NotInstalled => (Tone::Quiet, "Not installed".into(), None),
        Paper::Closed => (
            Tone::Quiet,
            "Not open".into(),
            Some("Open a file in Paper to connect".into()),
        ),
        Paper::Foreign => (
            Tone::Bad,
            "Another program is using Paper's port".into(),
            Some(format!(
                "{} answers, and it isn't Paper",
                trek_core::paper::URL
            )),
        ),
        Paper::Running if !on => (Tone::Quiet, "Off".into(), Some("Paper is open".into())),
        Paper::Running => {
            let mut known: Vec<String> = vec![];
            known.extend(status.file.clone());
            match status.tools.len() {
                0 => {}
                1 => known.push("1 tool".into()),
                n => known.push(format!("{n} tools")),
            }
            known.extend(status.version.as_ref().map(|v| format!("Paper {v}")));
            // Its server answered, but not all the way: say so rather than a bare "Connected".
            if let Some(why) = &status.problem {
                known.push(why.clone());
            }
            (
                Tone::Good,
                "Connected".into(),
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
            .gap(px(7.))
            .pt(px(2.))
            .text_size(px(text::BODY))
            .line_height(relative(1.5))
            .child(
                div()
                    .flex_none()
                    .mt(px(7.))
                    .size(px(6.))
                    .rounded_full()
                    .bg(dot),
            )
            .child(
                div()
                    .flex_none()
                    .when(tone == Tone::Quiet, |el| el.text_color(muted))
                    .child(words),
            );
        match detail {
            Some(detail) => {
                let all: SharedString = detail.into();
                line.child(
                    div()
                        .min_w_0()
                        .text_color(muted)
                        // What's connected lists what it has, on one line (all of it in the
                        // tip); what isn't says what to do, in full.
                        .when(tone == Tone::Good, |el| {
                            el.text_ellipsis().whitespace_nowrap().overflow_hidden()
                        })
                        .child(all.clone()),
                )
                .tip(all)
                .into_any_element()
            }
            None => line.into_any_element(),
        }
    }

    /// A row's mark: a logo or an icon in a tile of one size, so every row's words line up.
    pub(super) fn mark(inner: impl IntoElement, filled: bool, cx: &App) -> AnyElement {
        div()
            .flex_none()
            .size(px(28.))
            .mt(px(1.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(radius::CONTROL))
            .overflow_hidden()
            .when(!filled, |el| el.bg(cx.theme().foreground.opacity(0.06)))
            .child(inner)
            .into_any_element()
    }

    /// An app's logo as a row's mark. `filled`: the picture is the whole tile (an app icon).
    pub(super) fn logo_mark(name: &str, filled: bool, cx: &App) -> AnyElement {
        let theme = if cx.theme().mode.is_dark() {
            "dark"
        } else {
            "light"
        };
        let size = if filled { 28. } else { 16. };
        Self::mark(
            img(SharedString::from(format!("logos/{theme}/{name}.png")))
                .size(px(size))
                .flex_none(),
            filled,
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
            .items_start()
            .gap(px(12.))
            .py(px(14.))
            .child(mark)
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(3.))
                    .child(div().text_size(px(text::TITLE)).font_medium().child(name))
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
                    message: format!("Couldn't open Paper: {e}"),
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
                    .label("Get Paper")
                    .on_click(|_, _, cx| cx.open_url(trek_core::paper::DOWNLOAD)),
            ),
            Paper::Closed => Some({
                let view = view.clone();
                kind(Button::new(id).small())
                    .label("Open Paper")
                    .on_click(move |_, _, cx| view.update(cx, |this, cx| this.open_paper(cx)))
            }),
            Paper::Foreign | Paper::Running => None,
        }
    }

    /// Paper's row: its state, its next step, and (once it's here) its switch. Its Set up opens
    /// the sheet.
    fn paper_row(&self, on: bool, cx: &mut Context<Self>) -> AnyElement {
        let status = self.paper.value.as_ref();
        let found = status.map(|s| s.found);
        let replaced = crate::workspace::paper_replaced(&self.workspace.read(cx).settings.tools);
        let (tone, words, detail) = paper_status(status, on, replaced);
        let view = cx.entity();
        let connected = found == Some(Paper::Running);
        let controls = h_flex()
            .gap_2()
            .children(Self::paper_step(&view, "paper-step", found, false))
            .child(
                Button::new("paper-setup")
                    .small()
                    .ghost()
                    .label(if connected { "Details" } else { "Set up" })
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
            "Agents design on Paper's canvas: they read what's open, draw frames, and edit text and styles.",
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
                .title("Connect Paper")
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
                                .ghost()
                                .label("Learn more")
                                .on_click(|_, _, cx| cx.open_url(trek_core::paper::DOCS)),
                        )
                        .child(
                            Button::new("paper-done")
                                .map(|b| if step_left { b.outline() } else { b.primary() })
                                .label("Done")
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
        title: &'static str,
        detail: impl Into<SharedString>,
        action: Option<AnyElement>,
        cx: &App,
    ) -> AnyElement {
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        let detail: SharedString = detail.into();
        #[cfg(any(test, feature = "test-support"))]
        {
            super::shown::text(title);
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
            .mt(px(1.))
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
        let prompts = PAPER_PROMPTS.iter().enumerate().map(|(n, prompt)| {
            let workspace = workspace.clone();
            let view = view.clone();
            h_flex()
                .w_full()
                .gap(px(8.))
                .pl(px(12.))
                .pr(px(6.))
                .py(px(6.))
                .rounded(px(radius::BUTTON))
                .bg(theme.foreground.opacity(0.04))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(px(text::BODY))
                        .child(*prompt),
                )
                .child(
                    ui::icon_button(
                        SharedString::from(format!("paper-prompt-copy-{n}")),
                        IconName::Copy,
                        "Copy",
                    )
                    .on_click(move |_, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(prompt.to_string()))
                    }),
                )
                .child(
                    Button::new(SharedString::from(format!("paper-prompt-{n}")))
                        .small()
                        .outline()
                        .label("Try it")
                        .tooltip("Starts a new thread with this prompt, ready to send")
                        .on_click(move |_, window, cx| {
                            view.update(cx, |this, _| this.paper_sheet = false);
                            window.close_dialog(cx);
                            workspace.update(cx, |ws, cx| {
                                ws.new_thread(cx);
                                cx.emit(WorkspaceEvent::InsertIntoComposer(prompt.to_string()));
                            });
                        }),
                )
        });
        let tools = status.as_ref().and_then(paper_tools);
        let count = status.as_ref().map_or(0, |s| s.tools.len());
        let listed = |label: &'static str, names: String| {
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
            .gap(px(18.))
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
                                    .child("Paper's own MCP server, from its desktop app. No account or key: it runs on this computer."),
                            )
                            .child(Self::status_line("paper-sheet-status", tone, words, detail, cx)),
                    ),
            )
            .child(
                v_flex()
                    .gap(px(14.))
                    .child(Self::step(
                        1,
                        installed,
                        "Install Paper Desktop",
                        if installed {
                            "It's on this computer."
                        } else {
                            "Free to download from paper.design."
                        },
                        Self::paper_step(view, "paper-sheet-get", found.filter(|f| *f == Paper::NotInstalled), true)
                            .map(IntoElement::into_any_element),
                        cx,
                    ))
                    .child(Self::step(
                        2,
                        open,
                        "Open a file in Paper",
                        match (&file, open) {
                            (Some(file), true) => format!("{file} is open."),
                            (None, true) => "Paper is open.".to_string(),
                            _ => "Its server starts with the app; agents work in the file in front.".to_string(),
                        },
                        Self::paper_step(view, "paper-sheet-open", found.filter(|f| *f == Paper::Closed), true)
                            .map(IntoElement::into_any_element),
                        cx,
                    ))
                    .child(Self::step(
                        3,
                        on && !replaced,
                        "Give it to your agents",
                        "Every new session gets it, whichever agent runs: Claude Code, Codex, and any other agent or model in Trek.",
                        Some(switch.into_any_element()),
                        cx,
                    ))
                    .child(Self::step(
                        4,
                        false,
                        "Try a prompt",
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
                        .gap(px(10.))
                        .pt(px(14.))
                        .border_t_1()
                        .border_color(hair)
                        .child(
                            div()
                                .text_size(px(text::BODY))
                                .font_medium()
                                .child(format!("What agents can do: {count} tools")),
                        )
                        .when(!reads.is_empty(), |el| el.child(listed("Read", reads)))
                        .when(!changes.is_empty(), |el| {
                            el.child(listed("Draw and change", changes))
                        }),
                )
            })
            .child(
                v_flex()
                    .gap(px(8.))
                    .pt(px(12.))
                    .border_t_1()
                    .border_color(hair)
                    .child(h_flex().child(
                        Button::new("paper-by-hand")
                            .small()
                            .ghost()
                            .icon(if by_hand {
                                IconName::ChevronDown
                            } else {
                                IconName::ChevronRight
                            })
                            .label("Or, set it up by hand")
                            .on_click({
                                let view = view.clone();
                                move |_, _, cx| {
                                    view.update(cx, |this, cx| {
                                        this.paper_by_hand = !this.paper_by_hand;
                                        cx.notify();
                                    })
                                }
                            }),
                    ))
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
                                        .child("For an agent outside Trek, add an HTTP MCP server named paper at this address. In Trek there's nothing to add: the switch above does it."),
                                )
                                .child(
                                    h_flex()
                                        .gap(px(6.))
                                        .child(
                                            div()
                                                .px(px(8.))
                                                .py(px(4.))
                                                .rounded(px(radius::CONTROL))
                                                .bg(theme.foreground.opacity(0.05))
                                                .font_family(theme.mono_font_family.clone())
                                                .text_size(px(text::LABEL))
                                                .child(trek_core::paper::URL),
                                        )
                                        .child(
                                            ui::icon_button("paper-url-copy", IconName::Copy, "Copy")
                                                .on_click(|_, _, cx| {
                                                    cx.write_to_clipboard(ClipboardItem::new_string(
                                                        trek_core::paper::URL.to_string(),
                                                    ))
                                                }),
                                        ),
                                ),
                        )
                    }),
            )
            .into_any_element()
    }

    /// Figma's rows: its desktop app's server, then its remote server through each agent that
    /// may sign in to it.
    fn figma_rows(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let s = self.workspace.read(cx).settings.clone();
        let on = s.tools.figma_desktop;
        let running = self.figma_desktop.value;
        let checking = self.figma_desktop.loading();
        let (tone, words, detail): (Tone, &str, Option<String>) = match running {
            None => (Tone::Quiet, "Checking…", None),
            Some(true) if on => (
                Tone::Good,
                "Connected",
                Some(format!("Sessions get it as {FIGMA_DESKTOP_SERVER}")),
            ),
            Some(true) => (Tone::Quiet, "Off", Some("Figma's server is running".into())),
            Some(false) => (
                Tone::Quiet,
                "Not open",
                Some("In Figma, open a design file, press Shift-D, and turn on Enable desktop MCP server".into()),
            ),
        };
        let desktop_controls = h_flex()
            .gap_2()
            .when(running == Some(false), |el| {
                el.child(
                    Button::new("figma-desktop-check")
                        .small()
                        .outline()
                        .loading(checking)
                        .icon(IconName::RefreshCw)
                        .label("Check again")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.figma_desktop.invalidate();
                            cx.notify();
                        })),
                )
            })
            .child(
                div()
                    .pl_1()
                    .child(self.switch("figma-desktop", on, |s, v| s.tools.figma_desktop = v)),
            );
        let mut rows = vec![Self::integration(
            Self::logo_mark("figma", false, cx),
            "Figma",
            "Agents read the design open in Figma's desktop app: frames, variables and components. Needs a Dev or Full seat.",
            Self::status_line("figma-desktop-status", tone, words, detail, cx),
            desktop_controls,
            cx,
        )];

        let links = self.tools.value.as_ref().map(|p| p.figma.clone());
        for agent in [AgentId::ClaudeCode, AgentId::Codex] {
            let link = links
                .as_ref()
                .and_then(|l| l.iter().find(|(a, _)| *a == agent).map(|(_, l)| *l));
            let claude = agent == AgentId::ClaudeCode;
            let (name, title) = if claude {
                ("Claude Code", "Figma in Claude Code")
            } else {
                ("Codex", "Figma in Codex")
            };
            let about = if claude {
                "Figma's remote server, signed in with your Figma account in Claude Code. After connecting, type /mcp there, choose figma, and Authenticate."
            } else {
                "Figma's remote server, signed in with your Figma account in Codex. Connecting opens Figma's sign-in in your browser."
            };
            let (tone, words): (Tone, String) = match link {
                None => (Tone::Quiet, "Checking…".into()),
                // Its server is in the agent's setup; whether it's signed in there is the
                // agent's to say.
                Some(FigmaLink::Connected) => (Tone::Good, format!("Set up in {name}")),
                Some(FigmaLink::NotConnected) => (Tone::Quiet, "Not connected".into()),
                Some(FigmaLink::NotInstalled) => (Tone::Quiet, format!("{name} isn't installed")),
            };
            let key = agent.key();
            let controls: AnyElement = match link {
                Some(FigmaLink::NotConnected) => h_flex()
                    .gap_2()
                    .when(claude, |el| {
                        el.child(Button::new("figma-claude-plugin").small().ghost().label("Use the plugin").tooltip("Figma's plugin for Claude Code: the remote server plus Figma's skills").on_click(cx.listener(
                            |this, _, window, cx| {
                                this.workspace.update(cx, |_, cx| cx.emit(WorkspaceEvent::RunInTerminal { command: CLAUDE_PLUGIN.into(), cwd: None }));
                                this.tools.invalidate();
                                crate::toast::push(window, "Then, in Claude Code, type /mcp, choose figma, and Authenticate.", cx);
                            },
                        )))
                    })
                    .child(Button::new(SharedString::from(format!("figma-connect-{key}"))).small().outline().icon(IconName::Plus).label("Connect").on_click(cx.listener({
                        let agent = agent.clone();
                        move |this, _, window, cx| {
                            let Some(command) = connect_command(&agent) else { return };
                            this.workspace.update(cx, |_, cx| cx.emit(WorkspaceEvent::RunInTerminal { command, cwd: None }));
                            // It's set up once the command has run: the page reads it again when shown.
                            this.tools.invalidate();
                            if agent == AgentId::ClaudeCode {
                                crate::toast::push(window, "Then, in Claude Code, type /mcp, choose figma, and Authenticate.", cx);
                            }
                        }
                    })))
                    .into_any_element(),
                _ => div().into_any_element(),
            };
            rows.push(Self::integration(
                Self::mark(ui::agent_logo(&agent, px(16.), cx), false, cx),
                title,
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
            ));
        }
        rows
    }

    /// Settings › Connections: apps, then the user's MCP servers and what agents already have.
    pub(super) fn connections_page(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let on = self.workspace.read(cx).settings.tools.paper;
        let mut apps = vec![self.paper_row(on, cx)];
        apps.extend(self.figma_rows(cx));
        // asc-mcp is a Swift program for the Mac.
        if cfg!(target_os = "macos") {
            apps.push(self.app_store_connect_row(cx));
        }
        let mut out = vec![
            Self::first_heading("Apps", cx),
            ui::group(apps, cx),
            div()
                .pt_3()
                .child(Self::note(
                    "Figma lets only apps it has approved sign in to its remote server, so Trek connects it through Claude Code and Codex. On a View or Collab seat, Figma allows 20 calls a month.",
                    cx,
                ))
                .into_any_element(),
        ];
        out.extend(self.password_managers_section(cx));
        out.extend(self.payments_section(cx));
        out.extend(self.mcp_sections(cx));
        out
    }
}

#[cfg(test)]
mod tests {
    // Not `super::*`: the gpui glob import brings its own `test` attribute.
    use super::{FigmaLink, Tone, connect_command, figma_links, paper_status, paper_tools};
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
