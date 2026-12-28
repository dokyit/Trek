//! The Share sheet (the thread's "⋯" › Share…, ⌘K's "Share thread…", Thread › Share… on a Mac): a
//! read-only copy of the thread, three ways. **Link** makes a secret GitHub gist with the GitHub
//! CLI and remembers it, so it can be copied, opened, updated or deleted later; **Export** saves the
//! thread as Markdown, a self-contained HTML page or its items as JSON; **Send to** hands it to the
//! paired iPhone (a notification that opens it there), continues it on a paired machine, or gives
//! it to the system's share (More…: the Mac's share menu, Windows' share window). What a copy
//! carries (tool calls, thinking, paths and secrets) is chosen once and goes for each (`render`).

pub mod gist;
pub mod render;
#[cfg(all(target_os = "macos", not(any(test, feature = "test-support"))))]
mod system;
#[cfg(windows)]
#[path = "share/windows.rs"]
mod system;
/// How often Windows asked for a share's data (the capture build's `share asked`).
#[cfg(all(windows, feature = "shots"))]
pub use system::ASKED as SHARE_ASKED;

use crate::composer::look;
use crate::fluent;
use crate::scale::{height, radius, text};
use crate::workspace::{Workspace, WorkspaceEvent};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, IconName, Sizable as _, StyledExt as _,
    WindowExt as _, h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use trek_i18n::{Said, said, t};

const WIDTH: f32 = 430.;
const PAD: f32 = crate::scale::space::XL;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Link,
    Export,
    SendTo,
}

/// What Export saves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Markdown,
    Html,
    Json,
}

impl Format {
    fn extension(self) -> &'static str {
        match self {
            Format::Markdown => "md",
            Format::Html => "html",
            Format::Json => "json",
        }
    }
}

/// Where Send to sends it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    Phone,
    Machine(String),
    /// The system's share: the Mac's share menu, Windows' share window.
    System,
}

#[cfg(any(test, feature = "test-support"))]
thread_local! {
    /// What tests would have handed the system's share, as (title, text): each GPUI test runs on
    /// a thread of its own.
    pub static SYSTEM_SHARES: std::cell::RefCell<Vec<(String, String)>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// Open the Share sheet for thread `id`.
pub fn open(workspace: Entity<Workspace>, id: &str, window: &mut Window, cx: &mut App) {
    open_on(workspace, id, Tab::Link, window, cx)
}

/// Open the Share sheet for thread `id` on `tab`.
pub fn open_on(
    workspace: Entity<Workspace>,
    id: &str,
    tab: Tab,
    window: &mut Window,
    cx: &mut App,
) {
    if workspace.read(cx).thread(id).is_none() {
        return;
    }
    let sheet = cx.new(|cx| ShareSheet::new(workspace, id.to_string(), tab, window, cx));
    window.open_dialog(cx, move |dialog, _, _| {
        dialog.w(px(WIDTH)).p(px(0.)).child(sheet.clone())
    });
}

pub struct ShareSheet {
    workspace: Entity<Workspace>,
    id: String,
    pub tab: Tab,
    /// "Anyone with the link can view": off, no link is made.
    pub public: bool,
    pub tools: bool,
    pub thinking: bool,
    pub redact: bool,
    /// The thread's gist, made now or before.
    pub gist: Option<gist::Gist>,
    /// What's under way (gh is running).
    busy: Option<String>,
    pub error: Option<Said>,
    pub format: Format,
    pub target: Option<Target>,
    _subscriptions: Vec<Subscription>,
}

impl ShareSheet {
    fn new(
        workspace: Entity<Workspace>,
        id: String,
        tab: Tab,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let target = Some(Target::Phone);
        let subs = vec![cx.observe(&workspace, |_, _, cx| cx.notify())];
        Self {
            gist: gist::remembered(&id),
            workspace,
            id,
            tab,
            public: true,
            tools: true,
            thinking: false,
            redact: true,
            busy: None,
            error: None,
            format: Format::Markdown,
            target,
            _subscriptions: subs,
        }
    }

    fn options(&self) -> render::Options {
        render::Options {
            tools: self.tools,
            thinking: self.thinking,
        }
    }

    /// The thread's title and items as the options have them.
    fn prepared(
        &self,
        options: render::Options,
        cx: &App,
    ) -> (String, Vec<trek_core::store::Item>) {
        let ws = self.workspace.read(cx);
        let thread = ws.thread(&self.id);
        let title = thread.map(|t| t.title.clone()).unwrap_or_default();
        let project = thread.and_then(|t| ws.project_dir(t));
        let redact = self
            .redact
            .then(|| render::Redact::here(project.as_deref()));
        let items = render::prepare(ws.transcript_items(&self.id), options, redact.as_ref());
        (title, items)
    }

    /// The thread as Markdown, as the options have it (what a link and More… carry).
    pub fn markdown(&self, cx: &App) -> String {
        let (title, items) = self.prepared(self.options(), cx);
        render::markdown(&title, &items)
    }

    /// The file Export saves: its name and what's in it.
    pub fn export(&self, format: Format, cx: &App) -> (String, String) {
        let ws = self.workspace.read(cx);
        let thread = ws.thread(&self.id).cloned();
        let title = thread.as_ref().map(|t| t.title.clone()).unwrap_or_default();
        let agent = thread
            .as_ref()
            .map(|t| t.agent.display_name())
            .unwrap_or_default();
        let name = format!("{}.{}", render::slug(&title), format.extension());
        let contents = match format {
            Format::Markdown => self.markdown(cx),
            Format::Html => {
                let (title, items) = self.prepared(self.options(), cx);
                let subtitle = format!(
                    "{} · shared from Trek on {}",
                    agent,
                    chrono::Local::now().format("%-d %B %Y")
                );
                render::html(&title, &agent, &subtitle, &items)
            }
            // Every item, as stored; with paths and secrets hidden if that's on.
            Format::Json => {
                let all = render::Options {
                    tools: true,
                    thinking: true,
                };
                let (_, items) = self.prepared(all, cx);
                match thread {
                    Some(t) => render::json(&t, &items),
                    None => String::new(),
                }
            }
        };
        (name, contents)
    }

    fn title(&self, cx: &App) -> String {
        self.workspace
            .read(cx)
            .thread(&self.id)
            .map(|t| t.title.clone())
            .unwrap_or_default()
    }

    // ── Link ──

    fn create_link(&mut self, cx: &mut Context<Self>) {
        if !self.public || self.busy.is_some() {
            return;
        }
        let markdown = self.markdown(cx);
        let title = self.title(cx);
        let filename = format!("{}.md", render::slug(&title));
        let id = self.id.clone();
        self.run_gh(t!("share-link-creating"), cx, move || {
            let g = gist::create(gist::gh()?, &title, &filename, &markdown)?;
            gist::remember(&id, Some(g.clone()));
            Ok(Some(g))
        });
    }

    fn update_link(&mut self, cx: &mut Context<Self>) {
        let Some(g) = self.gist.clone().filter(|_| self.busy.is_none()) else {
            return;
        };
        let markdown = self.markdown(cx);
        let id = self.id.clone();
        self.run_gh(t!("share-link-updating"), cx, move || {
            let g = gist::update(gist::gh()?, &g, &markdown)?;
            gist::remember(&id, Some(g.clone()));
            Ok(Some(g))
        });
    }

    fn delete_link(&mut self, cx: &mut Context<Self>) {
        let Some(g) = self.gist.clone().filter(|_| self.busy.is_none()) else {
            return;
        };
        let id = self.id.clone();
        self.run_gh(t!("share-link-deleting"), cx, move || {
            match gist::delete(gist::gh()?, &g) {
                // Gone already (deleted on GitHub): forgotten here too.
                Ok(()) => {}
                Err(e) if e == said!("share-gist-gone") => {}
                Err(e) => return Err(e),
            }
            gist::remember(&id, None);
            Ok(None)
        });
    }

    /// Run `job` (gh) off the UI thread with `doing` shown; the gist it leaves is the thread's.
    fn run_gh(
        &mut self,
        doing: String,
        cx: &mut Context<Self>,
        job: impl FnOnce() -> Result<Option<gist::Gist>, Said> + Send + 'static,
    ) {
        self.busy = Some(doing);
        self.error = None;
        cx.notify();
        let task = cx.background_executor().spawn(async move { job() });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.busy = None;
                match result {
                    Ok(g) => this.gist = g,
                    Err(e) => this.error = Some(e),
                }
                cx.notify();
            });
        })
        .detach();
    }

    // ── Export ──

    fn save(&mut self, cx: &mut Context<Self>) {
        let (name, contents) = self.export(self.format, cx);
        let home = trek_core::paths::home();
        let downloads = home.join("Downloads");
        let dir = if downloads.is_dir() { downloads } else { home };
        let asked = cx.prompt_for_new_path(&dir, Some(&name));
        let ws = self.workspace.clone();
        cx.spawn(async move |_, cx| {
            let Ok(Ok(Some(path))) = asked.await else {
                return;
            };
            let message = match std::fs::write(&path, contents) {
                Ok(()) => t!(
                    "share-saved",
                    file = path
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_default()
                ),
                Err(e) => t!("share-not-saved", why = e.to_string()),
            };
            ws.update(cx, |_, cx| {
                cx.emit(WorkspaceEvent::Toast {
                    message,
                    undo: None,
                })
            });
        })
        .detach();
    }

    // ── Send to ──

    fn send(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(target) = self.target.clone() else {
            return;
        };
        let id = self.id.clone();
        match target {
            Target::Phone => {
                self.workspace
                    .update(cx, |ws, cx| ws.send_thread_to_phone(&id, cx));
                window.close_dialog(cx);
            }
            Target::Machine(host) => {
                // The conversation as Copy as Markdown has it: the machine is the user's own.
                let markdown = self.workspace.read(cx).transcript_markdown(&id);
                self.workspace.update(cx, |ws, cx| {
                    ws.continue_on_machine(&host, &id, &markdown, cx)
                });
                window.close_dialog(cx);
            }
            Target::System => self.share_through_system(window, cx),
        }
    }

    /// More…: the thread as Markdown to the system's share, over this window. The sheet stays up
    /// behind it, as it does on the Mac.
    fn share_through_system(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (title, text) = (self.title(cx), self.markdown(cx));
        #[cfg(any(test, feature = "test-support"))]
        {
            let _ = window;
            SYSTEM_SHARES.with(|s| s.borrow_mut().push((title, text)));
        }
        #[cfg(all(target_os = "macos", not(any(test, feature = "test-support"))))]
        {
            let _ = title;
            system::share_text(window, &text);
        }
        #[cfg(all(windows, not(any(test, feature = "test-support"))))]
        if let Err(e) = system::share_text(window, &title, &text) {
            tracing::warn!("share: Windows' share window: {e}");
            self.workspace.update(cx, |_, cx| {
                cx.emit(WorkspaceEvent::Failure {
                    message: t!("share-windows-failed"),
                })
            });
        }
        #[cfg(not(any(target_os = "macos", windows, test, feature = "test-support")))]
        let _ = (window, title, text);
    }

    fn primary(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.tab {
            Tab::Link if self.gist.is_some() => self.update_link(cx),
            Tab::Link => self.create_link(cx),
            Tab::Export => self.save(cx),
            Tab::SendTo => self.send(window, cx),
        }
    }
}

// ───────────────────────────── drawing ─────────────────────────────

fn note(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .text_size(px(text::LABEL))
        .line_height(relative(1.45))
        .text_color(cx.theme().muted_foreground)
        .child(text.into())
}

/// A switch with its label (and what it means, under it).
fn switch_row(
    id: &'static str,
    label: String,
    detail: Option<String>,
    on: bool,
    disabled: bool,
    set: impl Fn(&mut ShareSheet, bool) + 'static,
    cx: &mut Context<ShareSheet>,
) -> AnyElement {
    h_flex()
        .w_full()
        .gap(px(12.))
        .py(px(8.))
        .items_start()
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .gap(px(2.))
                .child(div().text_size(px(text::BODY)).child(label))
                .when_some(detail, |el, d| el.child(note(d, cx))),
        )
        .child(
            Switch::new(id)
                .checked(on)
                .small()
                .disabled(disabled)
                .on_click(cx.listener(move |this, v: &bool, _, cx| {
                    set(this, *v);
                    this.error = None;
                    cx.notify();
                })),
        )
        .into_any_element()
}

/// A choice in a list (Export's formats, Send to's places): icon, label, what it does; the
/// chosen one on the quiet fill with a check.
fn choice(
    id: impl Into<ElementId>,
    glyph: AnyElement,
    label: impl Into<SharedString>,
    detail: impl Into<SharedString>,
    chosen: bool,
    on_pick: impl Fn(&mut ShareSheet, &mut Window, &mut Context<ShareSheet>) + 'static,
    cx: &mut Context<ShareSheet>,
) -> AnyElement {
    let fill = crate::ui::chosen_place(cx);
    let hover = look::chip_fill(cx);
    let theme = cx.theme().clone();
    h_flex()
        .id(id)
        .test_support()
        .relative()
        .w_full()
        .min_h(px(44.))
        .px(px(12.))
        .py(px(8.))
        .gap(px(8.))
        .rounded(px(fluent::control(radius::BUTTON)))
        .cursor_pointer()
        .when(chosen, |el| el.bg(fill))
        .hover(move |s| s.bg(if chosen { fill } else { hover }))
        .children(fluent::selection_bar(chosen, cx))
        .child(
            div()
                .flex_none()
                .size(px(28.))
                .rounded(px(fluent::control(radius::BUTTON)))
                .border_1()
                .border_color(look::hairline(cx))
                .bg(look::card_fill(cx))
                .flex()
                .items_center()
                .justify_center()
                .child(glyph),
        )
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .text_size(px(text::BODY))
                        .font_weight(FontWeight::MEDIUM)
                        .child(label.into()),
                )
                .child(note(detail, cx).text_color(crate::ui::muted_in(chosen, cx))),
        )
        .when(chosen, |el| {
            el.child(
                Icon::new(IconName::Check)
                    .size(px(14.))
                    .text_color(theme.foreground),
            )
        })
        .on_click(cx.listener(move |this, _, window, cx| {
            on_pick(this, window, cx);
            cx.notify();
        }))
        .into_any_element()
}

fn icon(name: impl Into<Icon>, cx: &App) -> AnyElement {
    let icon: Icon = name.into();
    icon.size(px(15.))
        .text_color(cx.theme().muted_foreground)
        .into_any_element()
}

impl ShareSheet {
    fn options_rows(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        vec![
            switch_row(
                "share-tools",
                t!("share-tools"),
                None,
                self.tools,
                false,
                |this, v| this.tools = v,
                cx,
            ),
            switch_row(
                "share-thinking",
                t!("share-thinking"),
                None,
                self.thinking,
                false,
                |this, v| this.thinking = v,
                cx,
            ),
            switch_row(
                "share-redact",
                t!("share-hide"),
                Some(t!("share-hide-note")),
                self.redact,
                false,
                |this, v| this.redact = v,
                cx,
            ),
        ]
    }

    fn link_tab(&self, cx: &mut Context<Self>) -> Div {
        let busy = self.busy.is_some();
        let mut rows = vec![switch_row(
            "share-public",
            t!("share-anyone"),
            Some(if self.public {
                t!("share-anyone-on")
            } else {
                t!("share-anyone-off")
            }),
            self.public,
            busy,
            |this, v| this.public = v,
            cx,
        )];
        rows.extend(self.options_rows(cx));
        v_flex()
            .gap(px(2.))
            .children(rows)
            .when_some(self.gist.clone(), |el, g| {
                let (copy_url, open_url) = (g.url.clone(), g.url.clone());
                el.child(
                    v_flex()
                        .pt(px(12.))
                        .gap(px(8.))
                        .child(
                            h_flex()
                                .gap(px(6.))
                                .child(
                                    div()
                                        .id("share-url")
                                        .test_support()
                                        .flex_1()
                                        .min_w_0()
                                        .h(px(height::SMALL))
                                        .px(px(8.))
                                        .flex()
                                        .items_center()
                                        .rounded(px(fluent::control(radius::BUTTON)))
                                        .border_1()
                                        .border_color(look::hairline(cx))
                                        .text_size(px(text::LABEL))
                                        .child(div().truncate().child(g.url.clone())),
                                )
                                .child(
                                    Button::new("share-url-copy")
                                        .outline()
                                        .small()
                                        .icon(IconName::Copy)
                                        .label(t!("connections-copy"))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            cx.write_to_clipboard(ClipboardItem::new_string(
                                                copy_url.clone(),
                                            ));
                                            this.workspace.update(cx, |_, cx| {
                                                cx.emit(WorkspaceEvent::Toast {
                                                    message: t!("share-link-copied"),
                                                    undo: None,
                                                })
                                            });
                                        })),
                                )
                                .child(
                                    Button::new("share-url-open")
                                        .outline()
                                        .small()
                                        .icon(IconName::ExternalLink)
                                        .label(t!("palette-open"))
                                        .on_click(move |_, _, cx| cx.open_url(&open_url)),
                                ),
                        )
                        .child(
                            h_flex()
                                .gap(px(8.))
                                .child(
                                    note(
                                        t!(
                                            "share-link-when",
                                            when = crate::time::in_a_sentence(g.at)
                                        ),
                                        cx,
                                    )
                                    .flex_1(),
                                )
                                .child(
                                    Button::new("share-delete")
                                        .ghost()
                                        .small()
                                        .label(t!("share-link-delete"))
                                        .destructive()
                                        .disabled(busy)
                                        .on_click(
                                            cx.listener(|this, _, _, cx| this.delete_link(cx)),
                                        ),
                                ),
                        ),
                )
            })
            .when_some(self.busy.clone(), |el, doing| {
                el.child(
                    h_flex()
                        .id("share-busy")
                        .test_support()
                        .pt(px(8.))
                        .gap(px(8.))
                        .child(Spinner::new().xsmall())
                        .child(note(doing, cx)),
                )
            })
            .when_some(self.error.clone(), |el, why| {
                el.child(
                    div()
                        .id("share-error")
                        .test_support()
                        .pt(px(8.))
                        .text_size(px(text::BODY))
                        .line_height(relative(1.45))
                        .text_color(crate::palette::red(cx))
                        .child(why.shown().into_owned()),
                )
            })
    }

    fn export_tab(&self, cx: &mut Context<Self>) -> Div {
        let formats = [
            (
                Format::Markdown,
                t!("share-markdown"),
                t!("share-markdown-note"),
                icon(IconName::FileText, cx),
            ),
            (
                Format::Html,
                t!("share-html"),
                t!("share-html-note"),
                icon(IconName::Globe, cx),
            ),
            (
                Format::Json,
                t!("share-json"),
                t!("share-json-note"),
                icon(crate::assets::Lucide::Braces, cx),
            ),
        ];
        let mut list = v_flex().gap(px(2.));
        for (i, (format, label, detail, glyph)) in formats.into_iter().enumerate() {
            list = list.child(choice(
                ("share-format", i),
                glyph,
                label,
                detail,
                self.format == format,
                move |this, _, _| this.format = format,
                cx,
            ));
        }
        v_flex().gap(px(8.)).child(list).child(
            v_flex()
                .pt(px(4.))
                .border_t_1()
                .border_color(look::hairline(cx))
                .children(self.options_rows(cx)),
        )
    }

    fn send_tab(&self, cx: &mut Context<Self>) -> Div {
        let ws = self.workspace.read(cx);
        let phone = ws.phone_name().unwrap_or_else(|| "iPhone".to_string());
        let phone_ready = ws.can_send_to_phone();
        let on = crate::machines::split_id(&self.id).map(|(h, _)| h.to_string());
        let machines: Vec<(String, String, bool)> = ws
            .machines
            .list
            .iter()
            .filter(|m| on.as_deref() != Some(m.id()))
            .map(|m| (m.id().to_string(), m.entry.name.clone(), m.reachable()))
            .collect();
        let mut list = v_flex().gap(px(2.)).child(choice(
            "share-to-phone",
            icon(crate::assets::Lucide::Smartphone, cx),
            phone,
            if phone_ready {
                t!("share-phone-note")
            } else {
                t!("share-phone-off")
            },
            self.target == Some(Target::Phone),
            |this, _, _| this.target = Some(Target::Phone),
            cx,
        ));
        for (host, name, reachable) in machines {
            let target = Target::Machine(host.clone());
            let chosen = self.target.as_ref() == Some(&target);
            list = list.child(choice(
                SharedString::from(format!("share-to-machine-{host}")),
                crate::composer::reach_dot(reachable, cx).into_any_element(),
                t!("thread-to-machine", name = &name),
                if reachable {
                    t!("share-machine-note", name = &name)
                } else {
                    t!("share-machine-off", name = &name)
                },
                chosen,
                move |this, _, _| this.target = Some(target.clone()),
                cx,
            ));
        }
        if cfg!(any(target_os = "macos", windows)) {
            list = list.child(choice(
                "share-to-system",
                icon(crate::assets::Lucide::Share, cx),
                t!("share-more"),
                t!("share-more-note"),
                self.target == Some(Target::System),
                |this, _, _| this.target = Some(Target::System),
                cx,
            ));
        }
        v_flex().child(list)
    }

    fn primary_label(&self, cx: &App) -> String {
        match self.tab {
            Tab::Link if self.gist.is_some() => t!("share-link-update"),
            Tab::Link => t!("share-link-create"),
            Tab::Export => t!("share-save"),
            Tab::SendTo => match &self.target {
                Some(Target::Machine(host)) => t!(
                    "thread-to-machine",
                    name = self
                        .workspace
                        .read(cx)
                        .machines
                        .get(host)
                        .map(|m| m.entry.name.clone())
                        .unwrap_or_default()
                ),
                Some(Target::System) => t!("menu-share"),
                _ => t!("keys-send"),
            },
        }
    }
}

impl Render for ShareSheet {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let title = self.title(cx);
        let view = cx.entity();
        let pick = move |tab: Tab, _: &mut Window, cx: &mut App| {
            view.update(cx, |this, cx| {
                this.tab = tab;
                this.error = None;
                cx.notify();
            })
        };
        let body = match self.tab {
            Tab::Link => self.link_tab(cx),
            Tab::Export => self.export_tab(cx),
            Tab::SendTo => self.send_tab(cx),
        };
        let primary_off = match self.tab {
            Tab::Link => self.busy.is_some() || (!self.public && self.gist.is_none()),
            Tab::SendTo => self.target.is_none(),
            Tab::Export => false,
        };
        let primary = self.primary_label(cx);
        v_flex()
            .id("share-sheet")
            .test_support()
            .w_full()
            .p(px(PAD))
            .gap(px(12.))
            .child(
                v_flex()
                    .gap(px(4.))
                    .child(
                        div()
                            .text_size(px(text::HEADING))
                            .font_semibold()
                            .line_clamp(2)
                            .child(t!("share-title", title = title)),
                    )
                    .child(note(t!("share-note"), cx)),
            )
            .child(h_flex().child(crate::ui::segmented(
                "share-tab",
                vec![
                    (Tab::Link, t!("share-tab-link")),
                    (Tab::Export, t!("share-tab-export")),
                    (Tab::SendTo, t!("share-tab-send")),
                ],
                self.tab,
                pick,
                cx,
            )))
            .child(body)
            .child(
                h_flex()
                    .gap(px(8.))
                    .justify_end()
                    .border_t_1()
                    .border_color(theme.foreground.opacity(0.07))
                    .pt(px(12.))
                    .child(
                        Button::new("share-done")
                            .small()
                            .ghost()
                            .label(t!("settings-setup-done"))
                            .on_click(|_, window, cx| window.close_dialog(cx)),
                    )
                    .child(
                        Button::new("share-primary")
                            .small()
                            .primary()
                            .label(primary)
                            .disabled(primary_off)
                            .on_click(cx.listener(|this, _, window, cx| this.primary(window, cx))),
                    ),
            )
    }
}
