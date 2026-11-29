//! Bots (sidebar › Bots): bots from other platforms and Trek's own, grouped by platform on the
//! left, the one picked on the right with its chat, its configuration, its controls and what it
//! did. Add bot picks a platform, takes its credential (kept in the keychain only), checks it and
//! lists that account's bots to import. What a platform can't do is shown as unavailable, with
//! why, where the control would be (`trek_core::bots::Capabilities`).
//!
//! A bot's words are drawn as plain text: no markdown, links or cards, nothing run.

use crate::fluent;
use crate::scale::{radius, text, to_rems};
use crate::ui;
use crate::workspace::Workspace;
use crate::workspace::bots::NewTrekBot;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputState, Textarea, TextareaState};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::path::PathBuf;
use trek_core::AgentId;
use trek_core::bots::{
    Account, Author, Bot, Can, Config, Control, Platform, Schedule, Status, TrekBot, UNAVAILABLE,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tab {
    Chat,
    Configure,
    Controls,
    Activity,
}

/// Add bot, under way.
struct Adding {
    platform: Option<Platform>,
    checking: bool,
    account: Option<Account>,
    error: Option<String>,
    /// Which of the account's bots to import.
    picked: Vec<bool>,
    agent: Option<AgentId>,
}

/// One text field and whether it's many lines.
enum Field {
    Line(Entity<InputState>),
    Text(Entity<TextareaState>),
}

impl Field {
    fn value(&self, cx: &App) -> String {
        match self {
            Field::Line(s) => s.read(cx).value().to_string(),
            Field::Text(s) => s.read(cx).value().to_string(),
        }
    }

    fn set(&self, value: &str, window: &mut Window, cx: &mut App) {
        match self {
            Field::Line(s) => s.update(cx, |s, cx| s.set_value(value.to_string(), window, cx)),
            Field::Text(s) => s.update(cx, |s, cx| s.set_value(value.to_string(), window, cx)),
        }
    }

    fn view(&self, label: &'static str) -> AnyElement {
        match self {
            Field::Line(s) => Input::new(s).small().into_any_element(),
            Field::Text(s) => Textarea::new(s)
                .aria_label(label)
                .text_size(px(text::BODY))
                .into_any_element(),
        }
    }
}

/// The text fields the page edits.
struct Fields {
    name: Field,
    instructions: Field,
    model: Field,
    description: Field,
    short: Field,
    commands: Field,
    role: Field,
    schedule: Field,
    routine: Field,
    secret: Field,
    endpoint: Field,
    remote: Field,
    message: Field,
}

pub struct BotsView {
    workspace: Entity<Workspace>,
    focus: FocusHandle,
    tab: Tab,
    adding: Option<Adding>,
    /// The conversation shown, per bot.
    conversation: Option<(String, String)>,
    /// Files to go with the next message.
    files: Vec<PathBuf>,
    fields: Fields,
    /// The bot the configuration fields were filled from.
    filled_for: Option<String>,
    /// The agent picked for the Trek bot being configured.
    agent: Option<AgentId>,
    saving: bool,
    note: Option<(String, bool)>,
    /// The workspace's pick count last seen (`BotsState::picks`).
    picks: u64,
    /// The bot whose Remove was pressed once (the second press removes it).
    confirm_remove: Option<String>,
    _subs: Vec<Subscription>,
}

impl BotsView {
    pub fn new(workspace: Entity<Workspace>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let line = |placeholder: &'static str, window: &mut Window, cx: &mut Context<Self>| {
            Field::Line(cx.new(|cx| InputState::new(window, cx).placeholder(placeholder)))
        };
        let text = |placeholder: &'static str,
                    rows: usize,
                    window: &mut Window,
                    cx: &mut Context<Self>| {
            Field::Text(cx.new(|cx| {
                TextareaState::new(window, cx)
                    .auto_grow(rows, 12)
                    .placeholder(placeholder)
            }))
        };
        let fields = Fields {
            name: line("Name", window, cx),
            instructions: text("What it should always do", 4, window, cx),
            model: line("Model", window, cx),
            description: text("What people see before they start the bot", 2, window, cx),
            short: line("A line for its profile", window, cx),
            commands: text(
                "start - Start the bot\nhelp - What it can do",
                3,
                window,
                cx,
            ),
            role: line("Its role, e.g. Release scout", window, cx),
            schedule: line(
                "daily 09:00, weekdays 08:30 or every 4h (empty: none)",
                window,
                cx,
            ),
            routine: text("What it does when it runs on its own", 3, window, cx),
            secret: Field::Line(cx.new(|cx| {
                InputState::new(window, cx)
                    .masked(true)
                    .placeholder("Paste it here")
            })),
            endpoint: line("https://…", window, cx),
            remote: line("Optional", window, cx),
            message: Field::Text(cx.new(|cx| {
                TextareaState::new(window, cx)
                    .auto_grow(1, 8)
                    .placeholder("Message")
                    .submit_on_enter(true)
            })),
        };
        let mut subs = vec![cx.observe(&workspace, |_, _, cx| cx.notify())];
        if let Field::Text(m) = &fields.message {
            subs.push(cx.subscribe_in(
                m,
                window,
                |this, _, e: &gpui_kit::component::input::InputEvent, window, cx| {
                    if matches!(e, gpui_kit::component::input::InputEvent::PressEnter { .. }) {
                        this.send(window, cx);
                    }
                },
            ));
        }
        BotsView {
            workspace,
            focus: cx.focus_handle(),
            tab: Tab::Chat,
            adding: None,
            conversation: None,
            files: vec![],
            fields,
            filled_for: None,
            agent: None,
            saving: false,
            note: None,
            picks: 0,
            confirm_remove: None,
            _subs: subs,
        }
    }

    pub fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }

    fn selected(&self, cx: &App) -> Option<Bot> {
        let ws = self.workspace.read(cx);
        ws.bots
            .selected
            .as_deref()
            .and_then(|id| ws.bot(id))
            .cloned()
    }

    fn pick(&mut self, id: String, cx: &mut Context<Self>) {
        self.adding = None;
        self.confirm_remove = None;
        self.note = None;
        self.files.clear();
        self.workspace
            .update(cx, |ws, cx| ws.select_bot(Some(id), cx));
        cx.notify();
    }

    fn start_adding(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for f in [
            &self.fields.secret,
            &self.fields.endpoint,
            &self.fields.name,
            &self.fields.model,
            &self.fields.remote,
            &self.fields.role,
            &self.fields.instructions,
            &self.fields.schedule,
            &self.fields.routine,
        ] {
            f.set("", window, cx);
        }
        self.filled_for = None;
        self.adding = Some(Adding {
            platform: None,
            checking: false,
            account: None,
            error: None,
            picked: vec![],
            agent: None,
        });
        cx.notify();
    }

    /// The configuration fields, filled from `bot` (once per bot, so typing isn't undone).
    fn fill(&mut self, bot: &Bot, window: &mut Window, cx: &mut Context<Self>) {
        if self.filled_for.as_deref() == Some(&bot.id) {
            return;
        }
        self.filled_for = Some(bot.id.clone());
        let f = &self.fields;
        f.name.set(&bot.name, window, cx);
        let c = &bot.config;
        f.model
            .set(c.model.as_deref().unwrap_or_default(), window, cx);
        f.description
            .set(c.description.as_deref().unwrap_or_default(), window, cx);
        f.short.set(
            c.short_description.as_deref().unwrap_or_default(),
            window,
            cx,
        );
        f.commands
            .set(c.commands.as_deref().unwrap_or_default(), window, cx);
        let t = bot.trek.clone().unwrap_or_default();
        f.instructions.set(
            if bot.platform == Platform::Trek {
                &t.instructions
            } else {
                c.instructions.as_deref().unwrap_or_default()
            },
            window,
            cx,
        );
        f.role.set(&t.role, window, cx);
        f.schedule.set(
            &t.schedule.map(|s| s.text()).unwrap_or_default(),
            window,
            cx,
        );
        f.routine.set(&t.routine, window, cx);
        self.agent = t.agent.as_deref().map(AgentId::from_key);
        self.note = None;
    }

    // ---------- actions ----------

    fn send(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(bot) = self.selected(cx) else { return };
        let text = self.fields.message.value(cx);
        if text.trim().is_empty() && self.files.is_empty() {
            return;
        }
        if bot.platform == Platform::GrokBot {
            // Grok Bot takes no messages from programs: the app opens with it typed in, to send there.
            cx.open_url(&trek_core::bots::grok_bot::deep_link(
                bot.remote_id.as_deref(),
                &text,
            ));
            self.fields.message.set("", window, cx);
            return;
        }
        let conversation = self.conversation_of(&bot, cx);
        let files = std::mem::take(&mut self.files);
        self.workspace.update(cx, |ws, cx| {
            ws.bot_send(&bot.id, conversation, text, files, cx)
        });
        self.fields.message.set("", window, cx);
        cx.notify();
    }

    /// The conversation shown for `bot`: the one picked, else its standing one, else its newest.
    fn conversation_of(&self, bot: &Bot, cx: &App) -> Option<String> {
        if let Some((b, c)) = &self.conversation
            && *b == bot.id
        {
            return (!c.is_empty()).then(|| c.clone());
        }
        if bot.conversation.is_some() {
            return bot.conversation.clone();
        }
        if bot.platform == Platform::Trek {
            return None;
        }
        let ws = self.workspace.read(cx);
        ws.bots
            .log(&bot.id)
            .and_then(|l| l.conversations().first().map(|c| c.0.clone()))
    }

    fn pick_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some("Attach".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = rx.await else {
                return;
            };
            let _ = this.update(cx, |this, cx| {
                this.files.extend(paths);
                cx.notify();
            });
        })
        .detach();
    }

    fn check(&mut self, cx: &mut Context<Self>) {
        let Some(platform) = self.adding.as_ref().and_then(|a| a.platform) else {
            return;
        };
        let secret = self.fields.secret.value(cx);
        let endpoint = Some(self.fields.endpoint.value(cx)).filter(|e| !e.trim().is_empty());
        if secret.trim().is_empty() && platform != Platform::Custom {
            if let Some(a) = self.adding.as_mut() {
                a.error = Some(format!(
                    "Paste the {} first.",
                    platform.credential().unwrap_or("credential")
                ));
            }
            cx.notify();
            return;
        }
        let task = self
            .workspace
            .update(cx, |ws, cx| ws.bot_validate(platform, secret, endpoint, cx));
        if let Some(a) = self.adding.as_mut() {
            a.checking = true;
            a.error = None;
            a.account = None;
        }
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                if let Some(a) = this.adding.as_mut() {
                    a.checking = false;
                    match result {
                        Ok(account) => {
                            a.picked = vec![true; account.bots.len()];
                            a.account = Some(account);
                        }
                        Err(e) => a.error = Some(e.to_string()),
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn import(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(adding) = self.adding.as_ref() else {
            return;
        };
        let Some(platform) = adding.platform else {
            return;
        };
        let secret = self.fields.secret.value(cx);
        let endpoint = Some(self.fields.endpoint.value(cx)).filter(|e| !e.trim().is_empty());
        let name = self.fields.name.value(cx);
        let model = Some(self.fields.model.value(cx)).filter(|m| !m.trim().is_empty());
        let result: anyhow::Result<Option<String>> = if platform == Platform::Trek {
            let schedule = self.fields.schedule.value(cx);
            match parse_schedule(&schedule) {
                Err(e) => Err(anyhow::anyhow!(e)),
                Ok(schedule) => {
                    let new = NewTrekBot {
                        name,
                        role: self.fields.role.value(cx),
                        instructions: self.fields.instructions.value(cx),
                        agent: adding.agent.clone(),
                        model,
                        schedule,
                        routine: self.fields.routine.value(cx),
                    };
                    self.workspace
                        .update(cx, |ws, cx| ws.bot_add_trek(new, cx))
                        .map(Some)
                }
            }
        } else {
            let remotes: Vec<_> = adding
                .account
                .as_ref()
                .map(|a| {
                    a.bots
                        .iter()
                        .zip(&adding.picked)
                        .filter(|(_, on)| **on)
                        .map(|(r, _)| r.clone())
                        .collect()
                })
                .unwrap_or_default();
            let remote_id = Some(self.fields.remote.value(cx)).filter(|r| !r.trim().is_empty());
            self.workspace.update(cx, |ws, cx| {
                let mut last = None;
                if remotes.is_empty() {
                    let remote = remote_id.map(|id| trek_core::bots::Remote {
                        id: id.trim().to_string(),
                        name: name.clone(),
                        detail: String::new(),
                        conversation: None,
                    });
                    last = Some(ws.bot_add(
                        platform,
                        &secret,
                        endpoint.clone(),
                        remote,
                        &name,
                        model.clone(),
                        cx,
                    )?);
                } else {
                    for r in remotes {
                        // Each bot keeps its own copy of the credential, and its platform's name.
                        last = Some(ws.bot_add(
                            platform,
                            &secret,
                            endpoint.clone(),
                            Some(r),
                            "",
                            model.clone(),
                            cx,
                        )?);
                    }
                }
                Ok(last)
            })
        };
        match result {
            Ok(Some(id)) => {
                self.fields.secret.set("", window, cx);
                self.adding = None;
                self.tab = Tab::Chat;
                self.pick(id, cx);
            }
            Ok(None) => {}
            Err(e) => {
                if let Some(a) = self.adding.as_mut() {
                    a.error = Some(e.to_string());
                }
                cx.notify();
            }
        }
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        let Some(bot) = self.selected(cx) else { return };
        let caps = bot.platform.capabilities();
        let v = |f: &Field, cx: &App| Some(f.value(cx));
        let name = v(&self.fields.name, cx).filter(|n| !n.trim().is_empty());
        let mut config = Config::default();
        if caps.edit_name.yes() && bot.platform != Platform::Trek {
            config.name = name.clone();
        }
        if caps.edit_instructions.yes() && bot.platform != Platform::Trek {
            config.instructions = v(&self.fields.instructions, cx);
        }
        if caps.edit_model.yes() && bot.platform != Platform::Trek {
            config.model = v(&self.fields.model, cx).filter(|m| !m.trim().is_empty());
        }
        if caps.edit_profile.yes() {
            config.description = v(&self.fields.description, cx);
            config.short_description = v(&self.fields.short, cx);
            config.commands = v(&self.fields.commands, cx);
        }
        let trek = match bot.trek.clone() {
            Some(t) => match parse_schedule(&self.fields.schedule.value(cx)) {
                Ok(schedule) => Some(TrekBot {
                    role: self.fields.role.value(cx).trim().to_string(),
                    instructions: self.fields.instructions.value(cx).trim().to_string(),
                    agent: self.agent.as_ref().map(|a| a.key()),
                    model: v(&self.fields.model, cx).filter(|m| !m.trim().is_empty()),
                    schedule,
                    routine: self.fields.routine.value(cx).trim().to_string(),
                    ..t
                }),
                Err(e) => {
                    self.note = Some((e, true));
                    cx.notify();
                    return;
                }
            },
            None => None,
        };
        self.saving = true;
        self.note = None;
        let task = self.workspace.update(cx, |ws, cx| {
            ws.bot_configure(&bot.id, name, config, trek, cx)
        });
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.saving = false;
                this.note = Some(match result {
                    Ok(()) => ("Saved.".into(), false),
                    Err(e) => (e, true),
                });
                // Read back what the platform has now.
                this.filled_for = None;
                cx.notify();
            });
        })
        .detach();
    }

    fn control(&mut self, control: Control, cx: &mut Context<Self>) {
        let Some(bot) = self.selected(cx) else { return };
        self.workspace
            .update(cx, |ws, cx| ws.bot_control(&bot.id, control, cx));
    }

    // ---------- drawing ----------

    fn list(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let ws = self.workspace.read(cx);
        let needing = ws.threads_calling();
        let selected = ws.bots.selected.clone();
        let mut groups: Vec<AnyElement> = vec![];
        for platform in Platform::ALL {
            let in_it: Vec<&Bot> = ws
                .bots
                .bots
                .iter()
                .filter(|b| b.platform == platform)
                .collect();
            if in_it.is_empty() {
                continue;
            }
            groups.push(
                div()
                    .px(px(10.))
                    .pt(px(10.))
                    .pb(px(4.))
                    .text_size(px(text::LABEL))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme.muted_foreground)
                    .child(platform.label())
                    .into_any_element(),
            );
            for bot in in_it {
                let status = ws.bot_status(bot, &needing);
                let active = selected.as_deref() == Some(&bot.id) && self.adding.is_none();
                let id = bot.id.clone();
                groups.push(
                    v_flex()
                        .id(SharedString::from(format!("bot-row-{}", bot.id)))
                        .test_support()
                        .role(Role::Button)
                        .aria_label(format!(
                            "{}, {}, {}",
                            bot.name,
                            platform.label(),
                            status.label()
                        ))
                        .relative()
                        .px(px(10.))
                        .py(px(7.))
                        .gap(px(2.))
                        .rounded(px(fluent::control(radius::BUTTON)))
                        .cursor_pointer()
                        .when(active, |el| el.bg(theme.foreground.opacity(0.075)))
                        .when(!active, |el| {
                            el.hover(|s| s.bg(theme.foreground.opacity(0.04)))
                        })
                        .children(fluent::selection_bar(active, cx))
                        .child(
                            h_flex()
                                .gap(px(8.))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .truncate()
                                        .text_size(px(text::BODY))
                                        .font_weight(FontWeight::MEDIUM)
                                        .child(bot.name.clone()),
                                )
                                .child(status_mark(status, cx)),
                        )
                        .when(!bot.detail.is_empty(), |el| {
                            el.child(
                                div()
                                    .truncate()
                                    .text_size(to_rems(text::META))
                                    .text_color(theme.muted_foreground)
                                    .child(bot.detail.clone()),
                            )
                        })
                        .on_click(cx.listener(move |this, _, _, cx| this.pick(id.clone(), cx)))
                        .into_any_element(),
                );
            }
        }
        let empty = ws.bots.bots.is_empty();
        v_flex()
            .id("bot-list")
            .test_support()
            .w(px(260.))
            .flex_none()
            .h_full()
            .border_r_1()
            .border_color(theme.foreground.opacity(0.06))
            .child(
                h_flex()
                    .flex_none()
                    .h(px(44.))
                    .pl(px(16.))
                    .pr(px(8.))
                    .border_b_1()
                    .border_color(theme.foreground.opacity(0.06))
                    .child(
                        div()
                            .flex_1()
                            .text_size(px(text::TITLE))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("Bots"),
                    )
                    .child(
                        ui::icon_button("bot-add", crate::assets::Lucide::Plus, "Add bot")
                            .on_click(
                                cx.listener(|this, _, window, cx| this.start_adding(window, cx)),
                            ),
                    ),
            )
            .child(
                v_flex()
                    .id("bot-rows")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .px(px(6.))
                    .pb(px(6.))
                    .gap(px(1.))
                    .when(empty, |el| {
                        el.child(
                            div()
                                .p(px(12.))
                                .text_size(to_rems(text::META))
                                .text_color(theme.muted_foreground)
                                .child("No bots yet."),
                        )
                    })
                    .children(groups),
            )
            .into_any_element()
    }

    fn header(&self, bot: &Bot, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let ws = self.workspace.read(cx);
        let status = ws.bot_status(bot, &ws.threads_calling());
        let this = cx.entity().downgrade();
        h_flex()
            .flex_none()
            .h(px(52.))
            .px(px(24.))
            .gap(px(10.))
            .border_b_1()
            .border_color(theme.foreground.opacity(0.06))
            .child(
                div()
                    .text_size(px(text::HEADING))
                    .font_weight(FontWeight::SEMIBOLD)
                    .truncate()
                    .child(bot.name.clone()),
            )
            .child(
                div()
                    .text_size(px(text::LABEL))
                    .text_color(theme.muted_foreground)
                    .child(bot.platform.label()),
            )
            .child(status_mark(status, cx))
            .child(div().flex_1())
            .child(ui::segmented(
                "bot-tab",
                vec![
                    (Tab::Chat, "Chat"),
                    (Tab::Configure, "Configure"),
                    (Tab::Controls, "Controls"),
                    (Tab::Activity, "Activity"),
                ],
                self.tab,
                move |t, _, cx| {
                    let _ = this.update(cx, |this, cx| {
                        this.tab = t;
                        this.note = None;
                        cx.notify();
                    });
                },
                cx,
            ))
            .into_any_element()
    }

    fn chat(&self, bot: &Bot, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let caps = bot.platform.capabilities();
        let ws = self.workspace.read(cx);
        // Trek's own: each conversation is a thread, opened in full.
        if let Some(t) = &bot.trek {
            let agent = t
                .agent
                .as_deref()
                .map(|k| AgentId::from_key(k).display_name())
                .unwrap_or_else(|| "the default agent".into());
            let rows: Vec<AnyElement> = t
                .threads
                .iter()
                .rev()
                .filter_map(|id| {
                    ws.thread(id)
                        .map(|th| (id.clone(), th.title.clone(), th.updated_at))
                })
                .map(|(id, title, at)| {
                    let state = ws.thread_state(&id);
                    let open = id.clone();
                    h_flex()
                        .id(SharedString::from(format!("bot-thread-{id}")))
                        .test_support()
                        .px(px(12.))
                        .py(px(8.))
                        .gap(px(10.))
                        .rounded(px(fluent::control(radius::BUTTON)))
                        .cursor_pointer()
                        .hover(|s| s.bg(theme.foreground.opacity(0.04)))
                        .child(
                            Icon::new(crate::assets::Lucide::MessageSquare)
                                .size(px(14.))
                                .text_color(theme.muted_foreground),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_size(px(text::BODY))
                                .child(title),
                        )
                        .child(
                            div()
                                .text_size(to_rems(text::META))
                                .text_color(theme.muted_foreground)
                                .child(thread_words(state)),
                        )
                        .child(
                            div()
                                .text_size(to_rems(text::META))
                                .text_color(theme.muted_foreground)
                                .child(crate::time::relative(at)),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.workspace.update(cx, |ws, cx| {
                                ws.navigate(crate::workspace::Route::Thread(open.clone()), cx)
                            })
                        }))
                        .into_any_element()
                })
                .collect();
            let empty = rows.is_empty();
            return v_flex()
                .id("bot-chat")
                .test_support()
                .flex_1()
                .min_h_0()
                .child(
                    v_flex()
                        .id("bot-threads")
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .px(px(24.))
                        .py(px(18.))
                        .gap(px(2.))
                        .child(caption(format!("Each conversation is a Trek thread on {agent}: its approvals and questions come to your Inbox."), cx))
                        .when(empty, |el| el.child(quiet("No conversations yet. Write to it below.", cx)))
                        .children(rows),
                )
                .child(self.composer(bot, true, None, cx))
                .into_any_element();
        }
        if !caps.threads.yes() && bot.conversation.is_none() {
            // Grok Bot: no messaging API. What's typed opens in Grok Bot, to send there.
            return v_flex()
                .id("bot-chat")
                .test_support()
                .flex_1()
                .min_h_0()
                .child(
                    v_flex()
                        .flex_1()
                        .p(px(20.))
                        .gap(px(8.))
                        .child(unavailable("Messages", caps.threads, cx))
                        .child(caption("Type a message and Trek opens it in Grok Bot, typed in but not sent: you send it there.", cx)),
                )
                .child(self.composer(bot, true, Some("Open in Grok Bot"), cx))
                .into_any_element();
        }
        let log = ws.bots.log(&bot.id).cloned().unwrap_or_default();
        let conversations = log.conversations();
        let current = self.conversation_of(bot, cx);
        let messages = current
            .as_deref()
            .map(|c| log.conversation(c))
            .unwrap_or_default();
        let waiting = log.waiting();
        let can_start = bot.platform != Platform::Telegram && bot.conversation.is_none();
        let side = (caps.threads.yes()).then(|| {
            let id = bot.id.clone();
            v_flex()
                .id("bot-conversations")
                .test_support()
                .w(px(200.))
                .flex_none()
                .h_full()
                .overflow_y_scroll()
                .border_r_1()
                .border_color(theme.foreground.opacity(0.06))
                .p(px(6.))
                .gap(px(1.))
                .when(can_start, |el| {
                    let id = id.clone();
                    el.child(
                        Button::new("bot-new-conversation")
                            .small()
                            .ghost()
                            .icon(Icon::new(crate::assets::Lucide::SquarePen))
                            .label("New conversation")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.conversation = Some((id.clone(), String::new()));
                                cx.notify();
                            })),
                    )
                })
                .when(conversations.is_empty(), |el| {
                    el.child(div().p(px(8.)).child(quiet(
                        if bot.platform == Platform::Telegram {
                            "No chats yet. A bot can only answer someone who wrote to it first."
                        } else {
                            "No conversations yet."
                        },
                        cx,
                    )))
                })
                .children(conversations.iter().enumerate().map(|(i, (c, title, at))| {
                    let active = current.as_deref() == Some(c.as_str());
                    let waits = waiting.contains(c);
                    let (bid, cid) = (bot.id.clone(), c.clone());
                    let title = if title.is_empty() {
                        log.conversation(c)
                            .first()
                            .map(|m| one_line(&m.text, 40))
                            .unwrap_or_else(|| "Conversation".into())
                    } else {
                        title.clone()
                    };
                    h_flex()
                        .id(("bot-conversation", i))
                        .test_support()
                        .px(px(8.))
                        .py(px(6.))
                        .gap(px(6.))
                        .rounded(px(fluent::control(radius::BUTTON)))
                        .cursor_pointer()
                        .when(active, |el| el.bg(theme.foreground.opacity(0.075)))
                        .when(!active, |el| {
                            el.hover(|s| s.bg(theme.foreground.opacity(0.04)))
                        })
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_size(px(text::BODY))
                                .child(title),
                        )
                        .when(waits, |el| el.child(dot(crate::palette::needs_you(cx))))
                        .child(
                            div()
                                .text_size(to_rems(text::META))
                                .text_color(theme.muted_foreground)
                                .child(crate::time::relative(*at)),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.conversation = Some((bid.clone(), cid.clone()));
                            this.workspace
                                .update(cx, |ws, cx| ws.bot_seen(&bid, &cid, cx));
                            cx.notify();
                        }))
                }))
                .into_any_element()
        });
        let busy = ws.bots.busy.contains(&bot.id);
        let can_send = current.is_some() || can_start;
        h_flex()
            .id("bot-chat")
            .test_support()
            .flex_1()
            .min_h_0()
            .children(side)
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .child(
                        v_flex()
                            .id("bot-messages")
                            .test_support()
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            .px(px(20.))
                            .py(px(14.))
                            .gap(px(10.))
                            .child(caption("What a bot says is shown as text. Nothing in it is run or passed to Trek's agents.", cx))
                            .when(messages.is_empty(), |el| {
                                el.child(quiet(if can_send { "Nothing said yet." } else { "Pick a chat on the left." }, cx))
                            })
                            .children(messages.iter().map(|m| bubble(bot, m, cx)))
                            .when(busy, |el| el.child(quiet("Waiting for its answer…", cx))),
                    )
                    .child(self.composer(bot, can_send, None, cx)),
            )
            .into_any_element()
    }

    fn composer(
        &self,
        bot: &Bot,
        can_send: bool,
        send_label: Option<&'static str>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        let caps = bot.platform.capabilities();
        let paused = bot.paused && bot.platform != Platform::Trek;
        let busy = self.workspace.read(cx).bots.busy.contains(&bot.id);
        let blocked = paused || !can_send;
        let message = match &self.fields.message {
            // Bare: the card around it is the box.
            Field::Text(m) => Textarea::new(m)
                .aria_label("Message")
                .appearance(false)
                .text_size(px(text::BODY))
                .into_any_element(),
            Field::Line(m) => Input::new(m).appearance(false).into_any_element(),
        };
        v_flex()
            .id("bot-composer")
            .test_support()
            .flex_none()
            .m(px(12.))
            .p(px(8.))
            .gap(px(6.))
            .rounded(px(radius::CARD))
            .border_1()
            .border_color(theme.foreground.opacity(0.08))
            .bg(theme.foreground.opacity(0.02))
            .when(paused, |el| {
                el.child(caption(
                    format!("This bot is paused. {}", bot.platform.pause_means()),
                    cx,
                ))
            })
            .when(!self.files.is_empty(), |el| {
                el.child(h_flex().gap(px(6.)).flex_wrap().children(
                    self.files.iter().enumerate().map(|(i, f)| {
                        let name = f
                            .file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_default();
                        Button::new(("bot-file", i))
                            .xsmall()
                            .ghost()
                            .label(name)
                            .icon(Icon::new(crate::assets::Lucide::X))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if i < this.files.len() {
                                    this.files.remove(i);
                                }
                                cx.notify();
                            }))
                    }),
                ))
            })
            .child(div().px(px(4.)).text_size(px(text::BODY)).child(message))
            .child(
                h_flex()
                    .gap(px(6.))
                    .when(caps.attachments.yes(), |el| {
                        el.child(
                            ui::icon_button(
                                "bot-attach",
                                crate::assets::Lucide::Paperclip,
                                "Attach files",
                            )
                            .on_click(
                                cx.listener(|this, _, window, cx| this.pick_files(window, cx)),
                            ),
                        )
                    })
                    .when_some(
                        caps.attachments
                            .why_not()
                            .filter(|_| bot.platform != Platform::GrokBot),
                        |el, why| {
                            el.child(
                                div()
                                    .text_size(to_rems(text::META))
                                    .text_color(theme.muted_foreground)
                                    .child(why),
                            )
                        },
                    )
                    .child(div().flex_1())
                    .child(
                        Button::new("bot-send")
                            .small()
                            .primary()
                            .label(send_label.unwrap_or("Send"))
                            .icon(Icon::new(crate::assets::Lucide::Send))
                            .loading(busy)
                            .disabled(blocked)
                            .on_click(cx.listener(|this, _, window, cx| this.send(window, cx))),
                    ),
            )
            .into_any_element()
    }

    fn configure(&mut self, bot: &Bot, cx: &mut Context<Self>) -> AnyElement {
        let caps = bot.platform.capabilities();
        let trek = bot.platform == Platform::Trek;
        let mut rows: Vec<AnyElement> = vec![];
        let row = |label: &'static str, can: Can, field: AnyElement, cx: &App| -> AnyElement {
            match can {
                Can::Yes => field_row(label, field, cx),
                Can::No(_) => unavailable(label, can, cx),
            }
        };
        rows.push(row(
            "Name",
            caps.edit_name,
            self.fields.name.view("Name"),
            cx,
        ));
        if trek {
            rows.push(field_row("Role", self.fields.role.view("Role"), cx));
        }
        rows.push(row(
            if trek {
                "Standing instructions"
            } else {
                "Instructions"
            },
            caps.edit_instructions,
            self.fields.instructions.view("Instructions"),
            cx,
        ));
        if trek {
            let ws = self.workspace.read(cx);
            let ready = ws.ready_agents();
            let label = self
                .agent
                .as_ref()
                .map(|a| a.display_name())
                .unwrap_or_else(|| "Default agent".into());
            let me = cx.entity().downgrade();
            rows.push(field_row(
                "Agent",
                Button::new("bot-agent")
                    .small()
                    .outline()
                    .label(label)
                    .dropdown_menu(move |mut menu, _, _| {
                        let none = me.clone();
                        menu = menu.item(PopupMenuItem::new("Default agent").on_click(
                            move |_, _, cx| {
                                let _ = none.update(cx, |this, cx| {
                                    this.agent = None;
                                    cx.notify();
                                });
                            },
                        ));
                        for a in &ready {
                            let (me, a2) = (me.clone(), a.clone());
                            menu = menu.item(PopupMenuItem::new(a.display_name()).on_click(
                                move |_, _, cx| {
                                    let _ = me.update(cx, |this, cx| {
                                        this.agent = Some(a2.clone());
                                        cx.notify();
                                    });
                                },
                            ));
                        }
                        menu
                    })
                    .into_any_element(),
                cx,
            ));
        }
        rows.push(row(
            "Model",
            caps.edit_model,
            self.fields.model.view("Model"),
            cx,
        ));
        if caps.edit_profile.yes() {
            rows.push(field_row(
                "Description",
                self.fields.description.view("Description"),
                cx,
            ));
            rows.push(field_row(
                "Short description",
                self.fields.short.view("Short description"),
                cx,
            ));
            rows.push(field_row(
                "Commands",
                self.fields.commands.view("Commands"),
                cx,
            ));
        } else if !trek {
            rows.push(unavailable("Profile", caps.edit_profile, cx));
        }
        let editable = [
            caps.edit_name,
            caps.edit_instructions,
            caps.edit_model,
            caps.edit_profile,
        ]
        .iter()
        .any(|c| c.yes());
        let remote = matches!(bot.platform, Platform::Telegram | Platform::Manus);
        let id = bot.id.clone();
        let note = self.note.clone();
        v_flex()
            .id("bot-config")
            .test_support()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .px(px(24.))
            .py(px(18.))
            .gap(px(14.))
            .max_w(px(720.))
            .children(rows)
            .child(
                h_flex()
                    .gap(px(8.))
                    .pt(px(4.))
                    .when(editable, |el| {
                        el.child(
                            Button::new("bot-save")
                                .small()
                                .primary()
                                .label(if remote {
                                    format!("Save to {}", bot.platform.label())
                                } else {
                                    "Save".into()
                                })
                                .loading(self.saving)
                                .on_click(cx.listener(|this, _, _, cx| this.save(cx))),
                        )
                    })
                    .when(remote, |el| {
                        el.child(
                            Button::new("bot-reload")
                                .small()
                                .outline()
                                .label(format!("Read from {}", bot.platform.label()))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.filled_for = None;
                                    this.workspace
                                        .update(cx, |ws, cx| ws.bot_refresh_config(&id, cx));
                                })),
                        )
                    })
                    .when_some(note, |el, (n, bad)| {
                        el.child(
                            div()
                                .id("bot-config-note")
                                .test_support()
                                .text_size(px(text::LABEL))
                                .text_color(if bad {
                                    crate::palette::failed(cx)
                                } else {
                                    cx.theme().muted_foreground
                                })
                                .child(n),
                        )
                    }),
            )
            .into_any_element()
    }

    fn controls(&self, bot: &Bot, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let caps = bot.platform.capabilities();
        let mut rows: Vec<AnyElement> = vec![];
        match caps.pause {
            Can::Yes => rows.push(control_row(
                if bot.paused { "Paused" } else { "Active" },
                bot.platform.pause_means(),
                Button::new("bot-pause")
                    .small()
                    .outline()
                    .icon(Icon::new(if bot.paused {
                        crate::assets::Lucide::Play
                    } else {
                        crate::assets::Lucide::Pause
                    }))
                    .label(if bot.paused { "Resume" } else { "Pause" })
                    .on_click(cx.listener(|this, _, _, cx| {
                        let paused = this.selected(cx).is_some_and(|b| b.paused);
                        this.control(
                            if paused {
                                Control::Resume
                            } else {
                                Control::Pause
                            },
                            cx,
                        )
                    }))
                    .into_any_element(),
                cx,
            )),
            Can::No(_) => rows.push(unavailable("Pause and resume", caps.pause, cx)),
        }
        match caps.run_now {
            Can::Yes => rows.push(control_row(
                "Run now",
                if bot.platform == Platform::GrokBot {
                    "Starts the routine in Grok Bot. Grok Bot says only that it started, not what it did."
                } else {
                    "Runs its routine now, in a new thread."
                },
                Button::new("bot-run-now")
                    .small()
                    .outline()
                    .icon(Icon::new(crate::assets::Lucide::Play))
                    .label("Run now")
                    .loading(self.workspace.read(cx).bots.busy.contains(&bot.id))
                    .on_click(cx.listener(|this, _, _, cx| this.control(Control::RunNow, cx)))
                    .into_any_element(),
                cx,
            )),
            Can::No(_) => rows.push(unavailable("Run now", caps.run_now, cx)),
        }
        match (&bot.trek, caps.schedules) {
            (Some(t), Can::Yes) => {
                let next = t
                    .schedule
                    .and_then(|s| s.next_ms(t.last_run.unwrap_or(bot.created)));
                let when = match (t.schedule, next, bot.paused) {
                    (None, _, _) => {
                        "No schedule: it runs when you message it or press Run now.".to_string()
                    }
                    (Some(_), _, true) => {
                        "Paused: its schedule waits until you resume it.".to_string()
                    }
                    (Some(_), Some(n), false) => format!("Next run {}.", next_words(n)),
                    (Some(s), None, false) => s.text(),
                };
                rows.push(field_row(
                    "Schedule",
                    self.fields.schedule.view("Schedule"),
                    cx,
                ));
                rows.push(caption(when, cx));
                rows.push(field_row(
                    "Routine",
                    self.fields.routine.view("Routine"),
                    cx,
                ));
                rows.push(
                    h_flex()
                        .child(
                            Button::new("bot-save-schedule")
                                .small()
                                .primary()
                                .label("Save")
                                .loading(self.saving)
                                .on_click(cx.listener(|this, _, _, cx| this.save(cx))),
                        )
                        .into_any_element(),
                );
            }
            (_, can) => rows.push(unavailable(
                "Schedules",
                if can.yes() {
                    Can::No("This bot has no schedule.")
                } else {
                    can
                },
                cx,
            )),
        }
        if bot.platform == Platform::GrokBot {
            let link = trek_core::bots::grok_bot::deep_link(bot.remote_id.as_deref(), "");
            rows.push(control_row(
                "Open in Grok Bot",
                "Pausing, editing and scheduling a routine are in Grok Bot's app.",
                Button::new("bot-open-grok")
                    .small()
                    .outline()
                    .label("Open")
                    .on_click(move |_, _, cx| cx.open_url(&link))
                    .into_any_element(),
                cx,
            ));
        }
        let id = bot.id.clone();
        rows.push(
            div()
                .h(px(1.))
                .bg(theme.foreground.opacity(0.06))
                .into_any_element(),
        );
        rows.push(control_row(
            "Remove",
            if bot.platform == Platform::Trek {
                "Trek forgets this bot. Its threads stay, as any thread."
            } else {
                "Trek forgets this bot and deletes its credential from the keychain. The bot itself stays on its platform."
            },
            {
                let asking = self.confirm_remove.as_deref() == Some(bot.id.as_str());
                Button::new("bot-remove")
                    .small()
                    .outline()
                    .when(asking, |b| b.danger())
                    .label(if asking { "Remove, sure?" } else { "Remove bot" })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        // Asked once: the second press removes it.
                        if this.confirm_remove.as_deref() != Some(id.as_str()) {
                            this.confirm_remove = Some(id.clone());
                            cx.notify();
                            return;
                        }
                        this.confirm_remove = None;
                        this.filled_for = None;
                        this.workspace.update(cx, |ws, cx| ws.bot_remove(&id, cx));
                    }))
                    .into_any_element()
            },
            cx,
        ));
        v_flex()
            .id("bot-controls")
            .test_support()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .px(px(24.))
            .py(px(18.))
            .gap(px(14.))
            .max_w(px(720.))
            .children(rows)
            .when_some(self.note.clone(), |el, (n, bad)| {
                el.child(
                    div()
                        .text_size(px(text::LABEL))
                        .text_color(if bad {
                            crate::palette::failed(cx)
                        } else {
                            theme.muted_foreground
                        })
                        .child(n),
                )
            })
            .into_any_element()
    }

    fn activity(&self, bot: &Bot, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let ws = self.workspace.read(cx);
        let entries = ws
            .bots
            .log(&bot.id)
            .map(|l| l.activity.clone())
            .unwrap_or_default();
        v_flex()
            .id("bot-activity")
            .test_support()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .px(px(24.))
            .py(px(18.))
            .gap(px(6.))
            .when(entries.is_empty(), |el| el.child(quiet("Nothing yet.", cx)))
            .children(entries.iter().rev().take(200).map(|e| {
                h_flex()
                    .gap(px(12.))
                    .items_start()
                    .child(
                        div()
                            .w(px(96.))
                            .flex_none()
                            .text_size(to_rems(text::META))
                            .text_color(theme.muted_foreground)
                            .child(crate::time::relative(e.at)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(text::BODY))
                            .when(e.failed, |el| el.text_color(crate::palette::failed(cx)))
                            .child(e.text.clone()),
                    )
            }))
            .into_any_element()
    }

    fn add(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let Some(adding) = self.adding.as_ref() else {
            return div().into_any_element();
        };
        let mut body: Vec<AnyElement> = vec![];
        match adding.platform {
            None => {
                body.push(
                    div()
                        .text_size(px(text::DISPLAY_S))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("Add a bot")
                        .into_any_element(),
                );
                body.push(caption("Pick where it lives. Its credential goes in your system keychain, nowhere else.", cx));
                for p in Platform::ALL {
                    body.push(
                        h_flex()
                            .id(SharedString::from(format!(
                                "add-platform-{}",
                                platform_key(p)
                            )))
                            .test_support()
                            .role(Role::Button)
                            .aria_label(format!("{}: {}", p.label(), p.blurb()))
                            .gap(px(12.))
                            .px(px(14.))
                            .py(px(10.))
                            .rounded(px(radius::BUTTON))
                            .border_1()
                            .border_color(theme.foreground.opacity(0.08))
                            .cursor_pointer()
                            .hover(|s| s.bg(theme.foreground.opacity(0.04)))
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .gap(px(2.))
                                    .child(
                                        div()
                                            .text_size(px(text::BODY))
                                            .font_weight(FontWeight::MEDIUM)
                                            .child(p.label()),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(text::LABEL))
                                            .text_color(theme.muted_foreground)
                                            .child(p.blurb()),
                                    ),
                            )
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(a) = this.adding.as_mut() {
                                    a.platform = Some(p);
                                    a.error = None;
                                    a.account = None;
                                }
                                cx.notify();
                            }))
                            .into_any_element(),
                    );
                }
                body.push(
                    div()
                        .pt(px(10.))
                        .text_size(px(text::LABEL))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme.muted_foreground)
                        .child("Not available")
                        .into_any_element(),
                );
                for u in UNAVAILABLE {
                    body.push(
                        v_flex()
                            .id(SharedString::from(format!(
                                "add-unavailable-{}",
                                u.name.to_lowercase().replace(' ', "-")
                            )))
                            .test_support()
                            .px(px(14.))
                            .py(px(8.))
                            .gap(px(2.))
                            .child(
                                h_flex()
                                    .gap(px(8.))
                                    .child(
                                        div()
                                            .text_size(px(text::BODY))
                                            .text_color(theme.muted_foreground)
                                            .child(u.name),
                                    )
                                    .child(
                                        div()
                                            .text_size(to_rems(text::META))
                                            .text_color(theme.muted_foreground)
                                            .child(u.maker),
                                    )
                                    .child(pill("Unavailable", cx)),
                            )
                            .child(
                                div()
                                    .text_size(px(text::LABEL))
                                    .text_color(theme.muted_foreground)
                                    .child(u.why),
                            )
                            .into_any_element(),
                    );
                }
            }
            Some(p) => {
                body.push(
                    h_flex()
                        .gap(px(8.))
                        .child(
                            ui::icon_button(
                                "add-back",
                                gpui_kit::component::IconName::ChevronLeft,
                                "Back to platforms",
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(a) = this.adding.as_mut() {
                                    a.platform = None;
                                    a.account = None;
                                    a.error = None;
                                }
                                cx.notify();
                            })),
                        )
                        .child(
                            div()
                                .text_size(px(text::DISPLAY_S))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(format!("Add a {} bot", p.label())),
                        )
                        .into_any_element(),
                );
                body.push(caption(p.blurb(), cx));
                if p == Platform::Trek {
                    body.push(field_row("Name", self.fields.name.view("Name"), cx));
                    body.push(field_row("Role", self.fields.role.view("Role"), cx));
                    body.push(field_row(
                        "Standing instructions",
                        self.fields.instructions.view("Standing instructions"),
                        cx,
                    ));
                    let ready = self.workspace.read(cx).ready_agents();
                    let label = adding
                        .agent
                        .as_ref()
                        .map(|a| a.display_name())
                        .unwrap_or_else(|| "Default agent".into());
                    let me = cx.entity().downgrade();
                    body.push(field_row(
                        "Agent",
                        Button::new("add-agent")
                            .small()
                            .outline()
                            .label(label)
                            .dropdown_menu(move |mut menu, _, _| {
                                for a in &ready {
                                    let (me, a2) = (me.clone(), a.clone());
                                    menu =
                                        menu.item(PopupMenuItem::new(a.display_name()).on_click(
                                            move |_, _, cx| {
                                                let _ = me.update(cx, |this, cx| {
                                                    if let Some(ad) = this.adding.as_mut() {
                                                        ad.agent = Some(a2.clone());
                                                    }
                                                    cx.notify();
                                                });
                                            },
                                        ));
                                }
                                menu
                            })
                            .into_any_element(),
                        cx,
                    ));
                    body.push(field_row(
                        "Schedule",
                        self.fields.schedule.view("Schedule"),
                        cx,
                    ));
                    body.push(field_row(
                        "Routine",
                        self.fields.routine.view("Routine"),
                        cx,
                    ));
                    body.push(caption("It asks before acting, as any thread does: approvals and questions come to your Inbox and phone.", cx));
                } else {
                    if let Some(e) = p.endpoint() {
                        body.push(field_row(e, self.fields.endpoint.view(e), cx));
                    }
                    let label = p.credential().unwrap_or("Credential");
                    body.push(field_row(label, self.fields.secret.view(label), cx));
                    let mut note = h_flex().gap(px(10.)).child(
                        div()
                            .text_size(px(text::LABEL))
                            .text_color(theme.muted_foreground)
                            .child("Kept in your system keychain only. Never in a file or a log."),
                    );
                    if let Some(url) = p.credential_page() {
                        note = note.child(ui::web_link(
                            "add-credential-page",
                            "Where to get it",
                            url.to_string(),
                            cx,
                        ));
                    }
                    body.push(note.into_any_element());
                    body.push(
                        h_flex()
                            .child(
                                Button::new("add-check")
                                    .small()
                                    .outline()
                                    .label(if p == Platform::GrokBot {
                                        "Check"
                                    } else {
                                        "Check and list bots"
                                    })
                                    .loading(adding.checking)
                                    .on_click(cx.listener(|this, _, _, cx| this.check(cx))),
                            )
                            .into_any_element(),
                    );
                    if let Some(account) = &adding.account {
                        body.push(
                            div()
                                .text_size(px(text::BODY))
                                .font_weight(FontWeight::MEDIUM)
                                .child(account.name.clone())
                                .into_any_element(),
                        );
                        if let Some(n) = &account.note {
                            body.push(caption(n.clone(), cx));
                        }
                        for (i, r) in account.bots.iter().enumerate() {
                            let on = adding.picked.get(i).copied().unwrap_or(false);
                            body.push(
                                ui::check_row(
                                    SharedString::from(format!("add-pick-{i}")),
                                    format!("{}  {}", r.name, r.detail),
                                    on,
                                    false,
                                    cx,
                                )
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if let Some(p) =
                                        this.adding.as_mut().and_then(|a| a.picked.get_mut(i))
                                    {
                                        *p = !*p;
                                    }
                                    cx.notify();
                                }))
                                .into_any_element(),
                            );
                        }
                        if account.bots.is_empty() {
                            body.push(field_row("Name", self.fields.name.view("Name"), cx));
                            if p.capabilities().edit_model.yes() {
                                body.push(field_row("Model", self.fields.model.view("Model"), cx));
                                if !account.models.is_empty() {
                                    body.push(caption(
                                        format!("It can use: {}", short_list(&account.models, 8)),
                                        cx,
                                    ));
                                }
                            }
                            if p == Platform::GrokBot {
                                body.push(field_row(
                                    "Bot ID (for Open in Grok Bot)",
                                    self.fields.remote.view("Bot ID"),
                                    cx,
                                ));
                            }
                        }
                        let count = adding.picked.iter().filter(|p| **p).count();
                        body.push(
                            h_flex()
                                .child(
                                    Button::new("add-import")
                                        .small()
                                        .primary()
                                        .label(if account.bots.is_empty() {
                                            "Add bot".to_string()
                                        } else if count == 1 {
                                            "Import 1 bot".into()
                                        } else {
                                            format!("Import {count} bots")
                                        })
                                        .disabled(!account.bots.is_empty() && count == 0)
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.import(window, cx)
                                        })),
                                )
                                .into_any_element(),
                        );
                    }
                }
                if p == Platform::Trek {
                    body.push(
                        h_flex()
                            .child(
                                Button::new("add-import")
                                    .small()
                                    .primary()
                                    .label("Make bot")
                                    .on_click(
                                        cx.listener(|this, _, window, cx| this.import(window, cx)),
                                    ),
                            )
                            .into_any_element(),
                    );
                }
                if let Some(e) = &adding.error {
                    body.push(
                        div()
                            .id("add-error")
                            .test_support()
                            .text_size(px(text::LABEL))
                            .text_color(crate::palette::failed(cx))
                            .child(e.clone())
                            .into_any_element(),
                    );
                }
            }
        }
        v_flex()
            .id("bot-add-flow")
            .test_support()
            .flex_1()
            .h_full()
            .min_h_0()
            .overflow_y_scroll()
            .px(px(28.))
            .py(px(24.))
            .gap(px(10.))
            .max_w(px(680.))
            .children(body)
            .into_any_element()
    }

    fn empty(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        v_flex()
            .id("bots-empty")
            .test_support()
            .flex_1()
            .items_center()
            .justify_center()
            .gap(px(10.))
            .px(px(40.))
            .child(Icon::new(crate::assets::Lucide::Bot).size(px(28.)).text_color(theme.muted_foreground))
            .child(div().text_size(px(text::HEADING)).font_weight(FontWeight::SEMIBOLD).child("Your bots, in one place"))
            .child(
                div()
                    .max_w(px(440.))
                    .text_center()
                    .text_size(px(text::BODY))
                    .text_color(theme.muted_foreground)
                    .child("Add a Telegram bot, your Manus agents, a bot on OpenAI or xAI, a Grok Bot routine or any OpenAI-compatible endpoint. Or make one of Trek's own, on any agent you use."),
            )
            .child(Button::new("bots-empty-add").small().primary().label("Add bot").on_click(cx.listener(|this, _, window, cx| this.start_adding(window, cx))))
            .into_any_element()
    }
}

impl Render for BotsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.workspace.update(cx, |ws, cx| ws.bots_ensure(cx));
        // A bot picked from elsewhere (an alert, the palette) leaves Add bot.
        let picks = self.workspace.read(cx).bots.picks;
        if picks != self.picks {
            self.picks = picks;
            self.adding = None;
        }
        let bot = self.selected(cx);
        if let Some(b) = &bot
            && self.adding.is_none()
        {
            self.fill(b, window, cx);
            // Looking at a conversation is seeing it.
            if self.tab == Tab::Chat
                && let Some(c) = self.conversation_of(b, cx)
            {
                let id = b.id.clone();
                self.workspace.update(cx, |ws, cx| ws.bot_seen(&id, &c, cx));
            }
        }
        let error = bot.as_ref().and_then(|b| {
            self.workspace
                .read(cx)
                .bots
                .errors
                .get(&b.id)
                .cloned()
                .map(|e| (b.id.clone(), e))
        });
        let main = if self.adding.is_some() {
            self.add(cx)
        } else if let Some(b) = &bot {
            let body = match self.tab {
                Tab::Chat => self.chat(b, cx),
                Tab::Configure => self.configure(b, cx),
                Tab::Controls => self.controls(b, cx),
                Tab::Activity => self.activity(b, cx),
            };
            v_flex()
                .flex_1()
                .min_w_0()
                .h_full()
                .child(self.header(b, cx))
                .when_some(error, |el, (id, e)| {
                    el.child(
                        h_flex()
                            .id("bot-error")
                            .test_support()
                            .mx(px(20.))
                            .mt(px(10.))
                            .px(px(12.))
                            .py(px(8.))
                            .gap(px(10.))
                            .rounded(px(radius::BUTTON))
                            .bg(crate::palette::failed(cx).opacity(0.08))
                            .child(div().flex_1().text_size(px(text::LABEL)).child(e))
                            .child(
                                Button::new("bot-error-dismiss")
                                    .xsmall()
                                    .ghost()
                                    .label("Dismiss")
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.workspace
                                            .update(cx, |ws, cx| ws.bot_clear_error(&id, cx))
                                    })),
                            ),
                    )
                })
                .child(body)
                .into_any_element()
        } else {
            self.empty(cx)
        };
        h_flex()
            .id("bots")
            .test_support()
            .key_context("Bots")
            .track_focus(&self.focus)
            .size_full()
            .child(self.list(cx))
            .child(main)
    }
}

// ---------- pieces ----------

fn parse_schedule(text: &str) -> Result<Option<Schedule>, String> {
    if text.trim().is_empty() {
        Ok(None)
    } else {
        Schedule::parse(text).map(Some)
    }
}

/// Where one of a Trek bot's threads stands, in a word.
fn thread_words(state: crate::workspace::ThreadState) -> &'static str {
    use crate::workspace::ThreadState as S;
    match state {
        S::NeedsApproval => "Needs you",
        S::Working => "Working",
        S::Paused => "Paused",
        S::Failed => "Failed",
        S::Finished => "Done",
    }
}

fn platform_key(p: Platform) -> String {
    format!("{p:?}").to_lowercase()
}

fn short_list(items: &[String], n: usize) -> String {
    let mut out = items.iter().take(n).cloned().collect::<Vec<_>>().join(", ");
    if items.len() > n {
        out.push_str(&format!(" and {} more", items.len() - n));
    }
    out
}

fn one_line(s: &str, n: usize) -> String {
    let one = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if one.chars().count() > n {
        format!("{}…", one.chars().take(n).collect::<String>())
    } else {
        one
    }
}

/// When a run comes, in words.
fn next_words(ms: i64) -> String {
    use chrono::TimeZone as _;
    match chrono::Local.timestamp_millis_opt(ms).single() {
        Some(t) if t.date_naive() == chrono::Local::now().date_naive() => {
            format!("today at {}", t.format("%H:%M"))
        }
        Some(t) => t.format("%a %-d %b at %H:%M").to_string(),
        None => "soon".into(),
    }
}

fn dot(color: Hsla) -> AnyElement {
    div()
        .size(px(6.))
        .flex_none()
        .rounded_full()
        .bg(color)
        .into_any_element()
}

/// A bot's status: a dot in its run state's colour (ember for "needs you"), and the word.
fn status_mark(status: Status, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let color = crate::palette::run_state(status.run_state(), cx);
    h_flex()
        .flex_none()
        .gap(px(5.))
        .children(color.map(dot))
        .child(
            div()
                .text_size(to_rems(text::META))
                .text_color(match status {
                    Status::NeedsYou => crate::palette::needs_you_text(cx),
                    _ => theme.muted_foreground,
                })
                .child(status.label()),
        )
        .into_any_element()
}

fn caption(s: impl Into<SharedString>, cx: &App) -> AnyElement {
    div()
        .text_size(px(text::LABEL))
        .text_color(cx.theme().muted_foreground)
        .child(s.into())
        .into_any_element()
}

fn quiet(s: &'static str, cx: &App) -> AnyElement {
    div()
        .text_size(px(text::BODY))
        .text_color(cx.theme().muted_foreground)
        .child(s)
        .into_any_element()
}

fn field_row(label: &'static str, field: AnyElement, cx: &App) -> AnyElement {
    v_flex()
        .gap(px(5.))
        .child(
            div()
                .text_size(px(text::LABEL))
                .font_weight(FontWeight::MEDIUM)
                .text_color(cx.theme().muted_foreground)
                .child(label),
        )
        .child(field)
        .into_any_element()
}

/// Something this platform can't do, said where its control would be.
fn unavailable(label: &'static str, can: Can, cx: &App) -> AnyElement {
    let theme = cx.theme();
    v_flex()
        .id(SharedString::from(format!(
            "bot-unavailable-{}",
            label.to_lowercase().replace(' ', "-")
        )))
        .test_support()
        .gap(px(3.))
        .child(
            h_flex()
                .gap(px(8.))
                .child(
                    div()
                        .text_size(px(text::LABEL))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme.muted_foreground)
                        .child(label),
                )
                .child(pill("Unavailable", cx)),
        )
        .child(
            div()
                .text_size(px(text::LABEL))
                .text_color(theme.muted_foreground)
                .child(can.why_not().unwrap_or_default()),
        )
        .into_any_element()
}

/// A small grey tag, readable on Paper too.
fn pill(text_: &'static str, cx: &App) -> AnyElement {
    let theme = cx.theme();
    div()
        .px(px(6.))
        .rounded(px(radius::TAG))
        .bg(theme.foreground.opacity(0.1))
        .text_size(to_rems(text::META))
        .text_color(theme.foreground.opacity(0.75))
        .child(text_)
        .into_any_element()
}

fn control_row(
    title: &'static str,
    detail: &'static str,
    control: AnyElement,
    cx: &App,
) -> AnyElement {
    h_flex()
        .gap(px(16.))
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .gap(px(2.))
                .child(
                    div()
                        .text_size(px(text::BODY))
                        .font_weight(FontWeight::MEDIUM)
                        .child(title),
                )
                .child(
                    div()
                        .text_size(px(text::LABEL))
                        .text_color(cx.theme().muted_foreground)
                        .child(detail),
                ),
        )
        .child(control)
        .into_any_element()
}

/// One message, as plain text: the user's on the right, the bot's and other people's on the left.
fn bubble(bot: &Bot, m: &trek_core::bots::Message, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let mine = m.author == Author::You;
    let who = match &m.author {
        Author::You => "You".to_string(),
        Author::Bot => bot.name.clone(),
        Author::Person(name) => name.clone(),
    };
    v_flex()
        .w_full()
        .gap(px(3.))
        .when(mine, |el| el.items_end())
        .when(!mine, |el| el.items_start())
        .child(
            h_flex()
                .gap(px(6.))
                .child(
                    div()
                        .text_size(to_rems(text::META))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme.muted_foreground)
                        .child(who),
                )
                .child(
                    div()
                        .text_size(to_rems(text::META))
                        .text_color(theme.muted_foreground)
                        .child(crate::time::relative(m.at)),
                ),
        )
        .child(
            div()
                .max_w(px(560.))
                .px(px(12.))
                .py(px(8.))
                .rounded(px(radius::CARD))
                .when(mine, |el| el.bg(theme.foreground.opacity(0.07)))
                .when(!mine, |el| {
                    el.border_1().border_color(theme.foreground.opacity(0.08))
                })
                .text_size(px(text::BODY))
                .line_height(relative(1.5))
                // Text, never markup: a bot's words can't become links, cards or instructions.
                .child(SharedString::from(
                    if m.text.is_empty() && !m.attachments.is_empty() {
                        String::new()
                    } else {
                        m.text.clone()
                    },
                )),
        )
        .when(!m.attachments.is_empty(), |el| {
            el.child(
                div()
                    .text_size(to_rems(text::META))
                    .text_color(theme.muted_foreground)
                    .child(format!("Attached: {}", m.attachments.join(", "))),
            )
        })
        .into_any_element()
}

#[cfg(test)]
mod tests {
    // Not `super::*`: that brings GPUI's own `test` attribute in over the standard one.
    use super::{one_line, parse_schedule, short_list};

    #[test]
    fn an_empty_schedule_is_none_and_a_bad_one_says_why() {
        assert_eq!(parse_schedule("  "), Ok(None));
        assert!(parse_schedule("daily 9:00").unwrap().is_some());
        assert!(parse_schedule("whenever").is_err());
    }

    #[test]
    fn long_lists_and_lines_are_cut_short() {
        let models: Vec<String> = (0..10).map(|i| format!("m{i}")).collect();
        assert_eq!(short_list(&models, 2), "m0, m1 and 8 more");
        assert_eq!(one_line("a\n b   c", 10), "a b c");
        assert_eq!(one_line("abcdef", 3), "abc…");
    }
}
