//! A group chat on the Bots page: up to twelve of Trek's bots and the user in one chat. Each
//! line shows who said it with the bot's character; what a bot handed on, and to whom, is said
//! under it; a bot at work, or waiting on the user, shows under the last line until it answers.
//! The composer suggests names after an @. The rules are `trek_core::bots::group`.

use super::{
    BotsView, Grouping, avatar, caption, clock, day_divider, dot, local_day, mine, one_line, reply,
    thread_model,
};
use crate::scale::{radius, text, to_rems};
use crate::ui;
use crate::workspace::{ThreadState, Workspace};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, Textarea};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{ActiveTheme as _, Icon, Selectable as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use trek_core::bots::group::{self, Group, MOST_BOTS, Speaker};
use trek_core::bots::{Bot, Platform, Status};
use trek_core::store::{Item, ToolStatus};
use trek_i18n::{said, t};

/// The most names the composer suggests after an @.
const SUGGEST: usize = 6;

impl BotsView {
    /// The group the page shows, if it shows one.
    pub(super) fn shown_group(&self, cx: &App) -> Option<Group> {
        if self.hiring.is_some() || self.adding.is_some() || self.board {
            return None;
        }
        let ws = self.workspace.read(cx);
        ws.bots
            .group
            .as_deref()
            .and_then(|id| ws.group(id))
            .cloned()
    }

    /// New group (`editing` none) or a group's settings.
    pub(super) fn start_grouping(
        &mut self,
        editing: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let g = editing
            .as_deref()
            .and_then(|id| self.workspace.read(cx).group(id).cloned());
        let (name, picked, lead) = match &g {
            Some(g) => (g.name.clone(), g.members.clone(), g.lead.clone()),
            None => (String::new(), vec![], None),
        };
        self.fields
            .group_name
            .update(cx, |s, cx| s.set_value(name, window, cx));
        self.fold.list = false;
        self.hiring = None;
        self.adding = None;
        self.settings = false;
        self.board = false;
        self.grouping = Some(Grouping {
            editing,
            picked,
            lead,
            error: None,
            confirm_remove: false,
        });
        cx.notify();
    }

    fn save_group(&mut self, cx: &mut Context<Self>) {
        let Some(g) = self.grouping.as_ref() else {
            return;
        };
        let name = self.fields.group_name.read(cx).value().to_string();
        let (editing, picked, lead) = (g.editing.clone(), g.picked.clone(), g.lead.clone());
        let result = self.workspace.update(cx, |ws, cx| match &editing {
            Some(id) => ws
                .group_edit(id, &name, picked, lead, cx)
                .map(|_| id.clone()),
            None => ws.group_add(&name, picked, lead, cx),
        });
        match result {
            Ok(id) => {
                self.grouping = None;
                self.workspace.update(cx, |ws, cx| ws.select_group(&id, cx));
            }
            Err(e) => {
                if let Some(g) = self.grouping.as_mut() {
                    g.error = Some(e);
                }
            }
        }
        cx.notify();
    }

    pub(super) fn send_group(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        // Return while a name is suggested takes the name.
        if let Some(g) = self.workspace.read(cx).group(id).cloned()
            && let Some(name) = self.mention_to_complete(&g, cx)
        {
            self.complete_mention(&name, window, cx);
            return;
        }
        let text = self.fields.message.read(cx).value().to_string();
        if text.trim().is_empty() {
            return;
        }
        self.workspace
            .update(cx, |ws, cx| ws.group_send(id, &text, cx));
        self.clear_message(window, cx);
        cx.notify();
    }

    /// The groups' rows in the list, each with when it last said anything.
    pub(super) fn group_rows(
        &self,
        ws: &Workspace,
        query: &str,
        cx: &Context<Self>,
    ) -> Vec<(super::Place, SharedString, AnyElement)> {
        let theme = cx.theme().clone();
        let showing = ws.bots.group.clone();
        ws.bots
            .groups
            .iter()
            .filter(|g| query.is_empty() || g.name.to_lowercase().contains(query))
            .map(|g| {
                let bots = members(ws, g);
                let (needs, working) = ws.group_state(g);
                let state = match (needs, working) {
                    (true, _) => Status::NeedsYou,
                    (_, true) => Status::Working,
                    _ => Status::Done,
                };
                let unread = g.unread();
                let newest = g.newest();
                let at = newest.map_or(g.created, |l| l.at);
                let active = showing.as_deref() == Some(&g.id)
                    && self.grouping.is_none()
                    && self.hiring.is_none()
                    && self.adding.is_none();
                let line: AnyElement = if needs {
                    h_flex()
                        .gap(px(6.))
                        .child(dot(crate::palette::needs_you(cx)))
                        .child(
                            div()
                                .text_size(to_rems(text::META))
                                .text_color(crate::palette::needs_you_text(cx))
                                .child(t!("mark-needs-you")),
                        )
                        .into_any_element()
                } else if working {
                    // In blue, as a bot's own row says it. Nothing turns: this can be in sight all
                    // day.
                    div()
                        .truncate()
                        .text_size(to_rems(text::META))
                        .text_color(crate::palette::working(cx))
                        .child(working_words(ws, g))
                        .into_any_element()
                } else {
                    div()
                        .truncate()
                        .text_size(to_rems(text::META))
                        .text_color(theme.muted_foreground)
                        .child(newest.map(|l| said_by(ws, l)).unwrap_or_default())
                        .into_any_element()
                };
                let id = g.id.clone();
                let row = v_flex()
                    .id(SharedString::from(format!("group-row-{}", g.id)))
                    .test_support()
                    .role(Role::Button)
                    .aria_label(t!(
                        "bot-group-label",
                        group = &g.name,
                        count = g.members.len(),
                        new = unread
                    ))
                    .child(
                        h_flex()
                            .px(px(12.))
                            .py(px(8.))
                            .gap(px(12.))
                            .rounded(px(crate::fluent::control(radius::BUTTON)))
                            .cursor_pointer()
                            .when(active, |el| el.bg(crate::ui::chosen_place(cx)))
                            .when(!active, |el| {
                                el.hover(|s| s.bg(theme.foreground.opacity(0.035)))
                            })
                            .child(stack(&bots, 48.))
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .gap(px(2.))
                                    .child(
                                        h_flex()
                                            .gap(px(6.))
                                            .child(
                                                div()
                                                    .flex_none()
                                                    .max_w(px(130.))
                                                    .truncate()
                                                    .text_size(px(text::BODY))
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .child(g.name.clone()),
                                            )
                                            .child(
                                                div()
                                                    .flex_1()
                                                    .min_w_0()
                                                    .truncate()
                                                    .text_size(to_rems(text::META))
                                                    .text_color(crate::ui::muted_in(active, cx))
                                                    .child(t!(
                                                        "bot-group-size",
                                                        count = g.members.len()
                                                    )),
                                            )
                                            .when_some(newest, |el, l| {
                                                el.child(
                                                    div()
                                                        .flex_none()
                                                        .text_size(to_rems(text::META))
                                                        .text_color(crate::ui::muted_in(active, cx))
                                                        .child(clock(l.at)),
                                                )
                                            }),
                                    )
                                    .child(
                                        h_flex()
                                            .gap(px(8.))
                                            .child(div().flex_1().min_w_0().child(line))
                                            .when(unread > 0, |el| {
                                                el.child(super::count_badge(
                                                    unread, state, false, cx,
                                                ))
                                            }),
                                    ),
                            ),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.board = false;
                        this.adding = None;
                        this.hiring = None;
                        this.grouping = None;
                        this.settings = false;
                        this.workspace.update(cx, |ws, cx| ws.select_group(&id, cx));
                        cx.notify();
                    }))
                    .into_any_element();
                let key = SharedString::from(format!("group-{}", g.id));
                (super::place(state, at), key, row)
            })
            .collect()
    }

    // ---------- the group's chat ----------

    pub(super) fn group_view(
        &mut self,
        g: &Group,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let header = self.group_header(g, cx);
        let lines = self.group_lines(g, cx);
        // Opened, or a line came in: to the newest.
        let count = g.lines.len() + g.outs.len();
        if self.group_seen_lines.as_ref() != Some(&(g.id.clone(), count)) {
            self.group_seen_lines = Some((g.id.clone(), count));
            self.group_scroll.scroll_to_bottom();
        }
        let empty = lines.is_empty();
        let hello = empty.then(|| self.group_hello(g, cx));
        let composer = self.group_composer(g, window, cx);
        v_flex()
            .flex_1()
            .min_w_0()
            .h_full()
            .child(header)
            .child(
                v_flex()
                    .id("group-chat")
                    .test_support()
                    .flex_1()
                    .min_h_0()
                    .child(
                        v_flex()
                            .id("group-messages")
                            .test_support()
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            .track_scroll(&self.group_scroll)
                            .items_center()
                            .px(px(16.))
                            .py(px(16.))
                            .child(
                                v_flex()
                                    .w_full()
                                    .max_w(px(super::CHAT_W))
                                    .gap(px(12.))
                                    .children(hello)
                                    .children(lines),
                            ),
                    )
                    .child(composer),
            )
            .into_any_element()
    }

    fn group_header(&self, g: &Group, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let ws = self.workspace.read(cx);
        let bots = members(ws, g);
        let lead_bot = g.lead.as_deref().and_then(|l| ws.bot(l)).cloned();
        let lead = lead_bot.as_ref().map(|b| b.name.clone());
        let sub = match lead {
            Some(l) => t!("bot-group-size-lead", count = bots.len(), lead = l),
            None => t!("bot-group-size", count = bots.len()),
        };
        let id = g.id.clone();
        let narrow = self.narrow();
        // Each bot, to open its own chat.
        let each = h_flex()
            .gap(px(2.))
            .children(bots.iter().enumerate().map(|(i, b)| {
                let bid = b.id.clone();
                div()
                    .id(("group-member", i))
                    .test_support()
                    .role(Role::Button)
                    .aria_label(t!("bot-place-open", place = &b.name))
                    .cursor_pointer()
                    .rounded_full()
                    .p(px(2.))
                    .hover(|s| s.bg(theme.foreground.opacity(0.05)))
                    .child(avatar(b, 22.))
                    .on_click(cx.listener(move |this, _, _, cx| this.pick(bid.clone(), cx)))
            }));
        let settings = ui::icon_button(
            "group-settings-open",
            gpui_kit::component::IconName::Ellipsis,
            t!("bot-group-settings"),
        )
        .on_click({
            let id = id.clone();
            cx.listener(move |this, _, window, cx| {
                this.start_grouping(Some(id.clone()), window, cx)
            })
        });
        h_flex()
            .flex_none()
            .map(|el| match narrow {
                true => el.flex_wrap().py(px(8.)),
                false => el.h(px(60.)),
            })
            .px(px(16.))
            .gap(px(8.))
            .border_b_1()
            .border_color(theme.foreground.opacity(0.06))
            .children(self.list_button(cx))
            .child(
                h_flex()
                    .id("group-header")
                    .test_support()
                    .role(Role::Button)
                    .aria_label(format!("{}: settings", g.name))
                    .flex_1()
                    .min_w_0()
                    .gap(px(12.))
                    .cursor_pointer()
                    .child(match lead_bot.as_ref() {
                        // The lead's character stands for the group; the others are listed right.
                        Some(l) => avatar(l, 38.),
                        None => stack(&bots, 38.),
                    })
                    .child(
                        v_flex()
                            .min_w_0()
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(text::TITLE))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(g.name.clone()),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .text_size(to_rems(text::META))
                                    .text_color(theme.muted_foreground)
                                    .child(sub),
                            ),
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.start_grouping(Some(id.clone()), window, cx)
                    })),
            )
            .map(|el| match narrow {
                // Its bots on a line of their own.
                true => el.child(settings).child(each.w_full().flex_wrap()),
                false => el.child(each).child(settings),
            })
            .into_any_element()
    }

    fn group_hello(&self, g: &Group, cx: &App) -> AnyElement {
        let ws = self.workspace.read(cx);
        let bots = members(ws, g);
        let lead = g
            .lead
            .as_deref()
            .and_then(|l| ws.bot(l))
            .map(|b| b.name.clone());
        let line = match lead {
            Some(l) => t!("bot-group-hello-lead", lead = l),
            None => t!("bot-group-hello"),
        };
        v_flex()
            .id("group-hello")
            .test_support()
            .w_full()
            .pt(px(32.))
            .items_center()
            .gap(px(12.))
            .child(stack(&bots, 96.))
            .child(
                div()
                    .text_size(px(text::HEADING))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(g.name.clone()),
            )
            .child(
                div()
                    .max_w(px(420.))
                    .text_center()
                    .text_size(px(text::BODY))
                    .text_color(cx.theme().muted_foreground)
                    .child(line),
            )
            .into_any_element()
    }

    fn group_lines(&self, g: &Group, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut out: Vec<AnyElement> = vec![];
        let mut day: Option<chrono::NaiveDate> = None;
        for (i, line) in g.lines.iter().enumerate() {
            if let Some(d) = local_day(line.at)
                && day != Some(d)
            {
                day = Some(d);
                out.push(day_divider(d, cx));
            }
            let to_names = names(self.workspace.read(cx), &line.to);
            match &line.from {
                Speaker::You => {
                    out.push(mine(&line.text.shown(), false, cx));
                    if !to_names.is_empty() {
                        out.push(
                            div()
                                .id(("group-to", i))
                                .test_support()
                                .w_full()
                                .text_right()
                                .mt(px(-6.))
                                .text_size(to_rems(text::META))
                                .text_color(cx.theme().muted_foreground)
                                .child(t!("bot-group-to", names = and_list(&to_names)))
                                .into_any_element(),
                        );
                    }
                }
                Speaker::Bot(id) => {
                    let (bot, model) = {
                        let ws = self.workspace.read(cx);
                        (
                            ws.bot(id).cloned(),
                            line.thread.as_deref().and_then(|t| thread_model(ws, t)),
                        )
                    };
                    let Some(bot) = bot else {
                        out.push(trek_note(
                            i,
                            &t!(
                                "bot-group-gone-said",
                                text = one_line(&line.text.shown(), 200)
                            ),
                            cx,
                        ));
                        continue;
                    };
                    let md = self.answer(&line.id, &line.text.shown(), cx);
                    out.push(reply(
                        &bot,
                        model.as_deref(),
                        &line.text.shown(),
                        Some(md),
                        false,
                        true,
                        cx,
                    ));
                    // Whom it answered, when that was another bot (the lead it reports to).
                    let answered = line
                        .answers
                        .as_deref()
                        .and_then(|a| g.lines.iter().find(|l| l.id == a))
                        .and_then(|l| match &l.from {
                            Speaker::Bot(b) if b != id => {
                                self.workspace.read(cx).bot(b).map(|b| b.name.clone())
                            }
                            _ => None,
                        });
                    out.push(self.handed_line(i, &bot, line, &to_names, answered, cx));
                }
                Speaker::Trek => out.push(trek_note(i, &line.text.shown(), cx)),
            }
        }
        // Work under way: each bot at it, or waiting on the user, or next in line.
        for (i, o) in g.outs.iter().enumerate() {
            out.push(self.out_row(i, g, o, cx));
        }
        out
    }

    /// Under a bot's line: whom it handed work to, and its thread.
    fn handed_line(
        &self,
        i: usize,
        bot: &Bot,
        line: &group::Line,
        to: &[String],
        answered: Option<String>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        let words = match (to.is_empty(), line.report, answered) {
            (false, _, _) => t!("bot-group-handed", bot = &bot.name, names = and_list(to)),
            (true, true, _) => t!("bot-group-reported", bot = &bot.name),
            (true, false, Some(n)) => t!("bot-group-answered", names = n),
            (true, false, None) => String::new(),
        };
        let thread = line.thread.clone();
        h_flex()
            .id(("group-handed", i))
            .test_support()
            .mt(px(-6.))
            .mb(px(6.))
            .pl(px(12.))
            .gap(px(6.))
            .text_size(to_rems(text::META))
            .text_color(theme.muted_foreground)
            .child(
                Icon::new(crate::assets::Lucide::CornerDownRight)
                    .size(px(11.))
                    .text_color(theme.muted_foreground),
            )
            .when(!words.is_empty(), |el| el.child(words.clone()))
            .when_some(thread, |el, t| {
                el.when(!words.is_empty(), |el| el.child("·")).child(
                    div()
                        .id(("group-open", i))
                        .test_support()
                        .role(Role::Link)
                        .aria_label(t!("bot-group-open-thread", bot = &bot.name))
                        .cursor_pointer()
                        .hover(|s| s.text_color(theme.foreground).underline())
                        .child(t!("toast-open-thread"))
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.open_thread(t.clone(), cx)),
                        ),
                )
            })
            .into_any_element()
    }

    /// A piece of work under way in the group: the bot at it (with what it's doing), waiting on
    /// the user (with Review), or next.
    fn out_row(&self, i: usize, g: &Group, o: &group::Out, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let ws = self.workspace.read(cx);
        let Some(bot) = ws.bot(&o.bot).cloned() else {
            return div().into_any_element();
        };
        let thread = g
            .threads
            .get(&o.bot)
            .cloned()
            .filter(|t| ws.thread(t).is_some());
        let state = thread.as_deref().map(|t| ws.thread_state(t));
        let asks = thread.as_deref().and_then(|t| ws.bot_thread_asks(t));
        let doing = thread.as_deref().and_then(|t| {
            ws.bot_transcript(t).iter().rev().find_map(|it| match it {
                Item::Tool {
                    title,
                    status: ToolStatus::Running,
                    ..
                } => Some(one_line(title, 60)),
                _ => None,
            })
        });
        let needs = state == Some(ThreadState::NeedsApproval);
        // Its turn ended without answering the group (Trek quit, it was interrupted): it says so,
        // and the group can go on without it.
        let stopped = o.sent
            && state
                .is_some_and(|s| !matches!(s, ThreadState::Working | ThreadState::NeedsApproval));
        let (gid, sid) = (g.id.clone(), o.bot.clone());
        let (mark, words, color): (AnyElement, String, Hsla) = if stopped {
            (
                Icon::new(crate::assets::Lucide::Pause)
                    .size(px(11.))
                    .text_color(theme.muted_foreground)
                    .into_any_element(),
                t!("bot-group-stopped", bot = &bot.name),
                theme.muted_foreground,
            )
        } else if !o.sent {
            (
                Icon::new(crate::assets::Lucide::Clock)
                    .size(px(11.))
                    .text_color(theme.muted_foreground)
                    .into_any_element(),
                t!("bot-group-next", bot = &bot.name),
                theme.muted_foreground,
            )
        } else if needs {
            (
                dot(crate::palette::needs_you(cx)),
                t!(
                    "bot-group-needs-you",
                    bot = &bot.name,
                    ask = asks.unwrap_or_else(|| t!("bot-group-approval"))
                ),
                crate::palette::needs_you_text(cx),
            )
        } else {
            (
                Spinner::new()
                    .xsmall()
                    .color(crate::palette::working(cx))
                    .into_any_element(),
                match doing {
                    Some(d) => t!("bot-group-doing", bot = &bot.name, doing = d),
                    None => t!("bot-group-working", bot = &bot.name),
                },
                crate::palette::working(cx),
            )
        };
        let open = thread.filter(|_| o.sent).map(|t| {
            Button::new(("group-out-open", i))
                .xsmall()
                .map(|b| {
                    if needs {
                        crate::ui::ember_button(b, cx)
                    } else {
                        b.ghost()
                    }
                })
                .label(if needs {
                    t!("changes-review")
                } else {
                    t!("toast-open-thread")
                })
                .on_click(cx.listener(move |this, _, _, cx| this.open_thread(t.clone(), cx)))
        });
        let skip = stopped.then(|| {
            Button::new(("group-out-skip", i))
                .xsmall()
                .ghost()
                .label(t!("bot-group-skip"))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.workspace
                        .update(cx, |ws, cx| ws.group_skip(&gid, &sid, cx))
                }))
        });
        h_flex()
            .id(("group-out", i))
            .test_support()
            .w_full()
            .flex_wrap()
            .gap_x(px(8.))
            .gap_y(px(4.))
            .px(px(12.))
            .py(px(8.))
            .rounded(px(crate::fluent::surface(radius::CARD)))
            .border_1()
            .border_color(theme.foreground.opacity(0.09))
            .bg(theme.background)
            .child(avatar(&bot, 22.))
            .child(mark)
            .child(
                div()
                    .flex_1()
                    .flex_basis(px(130.))
                    .min_w_0()
                    .truncate()
                    .text_size(px(text::LABEL))
                    .text_color(color)
                    .child(words),
            )
            // Under the words where there's no room for both.
            .when(open.is_some() || skip.is_some(), |el| {
                el.child(
                    h_flex()
                        .flex_none()
                        .ml_auto()
                        .gap(px(8.))
                        .children(open)
                        .children(skip),
                )
            })
            .into_any_element()
    }

    fn group_composer(&self, g: &Group, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let _ = window;
        let theme = cx.theme().clone();
        let typed = self.fields.message.read(cx).value().to_string();
        let ws = self.workspace.read(cx);
        let bots = members(ws, g);
        // Names to suggest for the @word being typed.
        let suggestions: Vec<Bot> = match group::typing_mention(&typed) {
            Some(word) => {
                let word = word.to_lowercase();
                bots.iter()
                    .filter(|b| b.name.to_lowercase().starts_with(&word))
                    .filter(|b| !b.name.eq_ignore_ascii_case(word.trim()))
                    .take(SUGGEST)
                    .cloned()
                    .collect()
            }
            None => vec![],
        };
        v_flex()
            .flex_none()
            .items_center()
            .px(px(16.))
            .pb(px(16.))
            .child(
                crate::composer::look::message_box(cx)
                    .id("group-composer")
                    .test_support()
                    .max_w(px(super::CHAT_W))
                    .when(!suggestions.is_empty(), |el| {
                        el.child(
                            h_flex()
                                .id("group-mentions")
                                .test_support()
                                .gap(px(4.))
                                .flex_wrap()
                                .children(suggestions.iter().enumerate().map(|(i, b)| {
                                    let name = b.name.clone();
                                    h_flex()
                                        .id(("group-mention", i))
                                        .test_support()
                                        .role(Role::Button)
                                        .aria_label(t!("bot-group-mention", bot = &b.name))
                                        .gap(px(6.))
                                        .px(px(8.))
                                        .py(px(4.))
                                        .rounded(px(crate::fluent::control(radius::CONTROL)))
                                        .cursor_pointer()
                                        // The first is what Return takes.
                                        .bg(theme.foreground.opacity(if i == 0 {
                                            0.1
                                        } else {
                                            0.04
                                        }))
                                        .hover(|s| s.bg(theme.foreground.opacity(0.12)))
                                        .child(avatar(b, 18.))
                                        .child(
                                            div()
                                                .text_size(px(text::LABEL))
                                                .font_weight(FontWeight::MEDIUM)
                                                .child(format!("@{}", b.name)),
                                        )
                                        .child(
                                            div()
                                                .text_size(to_rems(text::META))
                                                .text_color(theme.muted_foreground)
                                                .child(b.role()),
                                        )
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            this.complete_mention(&name, window, cx)
                                        }))
                                })),
                        )
                    })
                    .child(
                        crate::composer::look::message_field().child(
                            Textarea::new(&self.fields.message)
                                .aria_label(t!("bot-message-to", bot = &g.name))
                                .appearance(false)
                                .text_size(px(text::BODY)),
                        ),
                    )
                    .child(
                        h_flex()
                            .gap(px(6.))
                            .child(
                                div()
                                    .text_size(px(text::LABEL))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme.muted_foreground)
                                    .child("@"),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(to_rems(text::META))
                                    .text_color(theme.muted_foreground)
                                    .child(t!("bot-group-composer", count = bots.len())),
                            )
                            .child(
                                Button::new("group-send")
                                    .with_size(px(crate::composer::look::CONTROL))
                                    .with_icon_size(px(crate::composer::look::CONTROL_GLYPH))
                                    .map(|b| crate::ui::send_button(b, self.wrote_nothing(cx), cx))
                                    .icon(
                                        Icon::new(gpui_kit::component::IconName::ArrowUp)
                                            .size(px(16.)),
                                    )
                                    .accessibility_label(t!("keys-send"))
                                    .tooltip(t!("keys-send"))
                                    .on_click(
                                        cx.listener(|this, _, window, cx| this.send(window, cx)),
                                    ),
                            ),
                    ),
            )
            .into_any_element()
    }

    /// The first bot of group `g` whose name the @word being typed starts (what Return takes).
    pub(super) fn mention_to_complete(&self, g: &Group, cx: &App) -> Option<String> {
        let typed = self.fields.message.read(cx).value().to_string();
        let word = group::typing_mention(&typed)?.to_lowercase();
        let ws = self.workspace.read(cx);
        members(ws, g)
            .into_iter()
            .find(|b| {
                let name = b.name.to_lowercase();
                name.starts_with(&word) && name != word.trim()
            })
            .map(|b| b.name)
    }

    /// Finish the @word being typed with `name`.
    fn complete_mention(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        let typed = self.fields.message.read(cx).value().to_string();
        let Some(at) = typed.rfind('@') else { return };
        let done = format!("{}@{name} ", &typed[..at]);
        let end = done.len();
        self.fields.message.update(cx, |s, cx| {
            s.set_value(done, window, cx);
            // Typing goes on after the name.
            s.set_selected_range(end..end, cx);
            s.focus(window, cx);
        });
        cx.notify();
    }

    // ---------- New group, and a group's settings ----------

    pub(super) fn group_form(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let Some(grouping) = self.grouping.as_ref() else {
            return div().into_any_element();
        };
        let editing = grouping.editing.clone();
        let picked = grouping.picked.clone();
        let lead = grouping.lead.clone();
        let error = grouping.error.clone();
        let confirm = grouping.confirm_remove;
        let ws = self.workspace.read(cx);
        let trek_bots: Vec<(Bot, Option<String>)> = ws
            .bots
            .bots
            .iter()
            .filter(|b| b.platform == Platform::Trek)
            .map(|b| {
                let cant = ws.bot_cant_join(b).map(|w| w.shown().into_owned());
                (b.clone(), cant)
            })
            // A bot that can't join isn't offered (one already in the group stays, to take out).
            .filter(|(b, cant)| cant.is_none() || picked.contains(&b.id))
            .collect();
        let mut body: Vec<AnyElement> = vec![];
        body.push(
            div()
                .text_size(px(text::DISPLAY_S))
                .font_weight(FontWeight::SEMIBOLD)
                .child(if editing.is_some() {
                    t!("bot-group-settings")
                } else {
                    t!("bot-group-new")
                })
                .into_any_element(),
        );
        body.push(caption(t!("bot-group-note"), cx));
        body.push(super::field_row(
            t!("settings-project-name"),
            Input::new(&self.fields.group_name)
                .small()
                .into_any_element(),
            cx,
        ));
        body.push(super::section(
            t!("bot-group-bots", picked = picked.len(), most = MOST_BOTS),
            cx,
        ));
        if trek_bots.len() < 2 {
            body.push(caption(t!("bot-group-needs-two"), cx));
        }
        for (i, (b, cant)) in trek_bots.iter().enumerate() {
            let on = picked.contains(&b.id);
            let is_lead = lead.as_deref() == Some(&b.id);
            let (bid, lid) = (b.id.clone(), b.id.clone());
            let blocked = cant.is_some() && !on;
            body.push(
                h_flex()
                    .id(("group-pick", i))
                    .test_support()
                    .role(Role::CheckBox)
                    .aria_label(match on {
                        true => t!("bot-group-picked", bot = &b.name),
                        false => b.name.clone(),
                    })
                    .gap(px(12.))
                    .px(px(12.))
                    .py(px(8.))
                    .rounded(px(crate::fluent::surface(radius::CARD)))
                    .border_1()
                    .border_color(if on {
                        theme.foreground.opacity(0.45)
                    } else {
                        theme.foreground.opacity(0.08)
                    })
                    .when(!blocked, |el| {
                        el.cursor_pointer()
                            .hover(|s| s.bg(theme.foreground.opacity(0.035)))
                    })
                    .when(!on && blocked, |el| el.opacity(0.45))
                    // Not its check box, whose edge has to be seen.
                    .child(
                        div()
                            .when(!on && !blocked, |el| el.opacity(0.7))
                            .child(avatar(b, 30.)),
                    )
                    .child(
                        v_flex()
                            .when(!on && !blocked, |el| el.opacity(0.7))
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .text_size(px(text::BODY))
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(b.name.clone()),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .text_size(to_rems(text::META))
                                    .text_color(theme.muted_foreground)
                                    .child(cant.clone().unwrap_or_else(|| b.role())),
                            ),
                    )
                    .when(!on && !blocked, |el| {
                        el.child(crate::ui::check_mark(false, None, cx))
                    })
                    .when(on, |el| {
                        el.child(
                            Button::new(("group-lead", i))
                                .xsmall()
                                .when(is_lead, |b| b.outline())
                                .when(!is_lead, |b| b.ghost())
                                .selected(is_lead)
                                .label(if is_lead {
                                    t!("bot-lead")
                                } else {
                                    t!("bot-group-make-lead")
                                })
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    if let Some(g) = this.grouping.as_mut() {
                                        g.lead = match g.lead.as_deref() == Some(&lid) {
                                            true => None,
                                            false => Some(lid.clone()),
                                        };
                                    }
                                    cx.notify();
                                })),
                        )
                        .child(
                            Icon::new(crate::assets::Lucide::Check)
                                .size(px(15.))
                                .text_color(theme.foreground),
                        )
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if blocked {
                            return;
                        }
                        let Some(g) = this.grouping.as_mut() else {
                            return;
                        };
                        g.error = None;
                        if let Some(at) = g.picked.iter().position(|p| *p == bid) {
                            g.picked.remove(at);
                            if g.lead.as_deref() == Some(&bid) {
                                g.lead = None;
                            }
                        } else if g.picked.len() >= MOST_BOTS {
                            g.error = Some(said!("bot-group-too-many", most = MOST_BOTS));
                        } else {
                            g.picked.push(bid.clone());
                            // The first bot already marked lead leads, unless one was picked.
                            if g.lead.is_none()
                                && this
                                    .workspace
                                    .read(cx)
                                    .bot(&bid)
                                    .and_then(|b| b.trek.as_ref())
                                    .is_some_and(|t| t.lead)
                            {
                                g.lead = Some(bid.clone());
                            }
                        }
                        cx.notify();
                    }))
                    .into_any_element(),
            );
        }
        if let Some(e) = error {
            body.push(
                div()
                    .id("group-error")
                    .test_support()
                    .text_size(px(text::LABEL))
                    .text_color(crate::palette::failed(cx))
                    .child(e.shown().into_owned())
                    .into_any_element(),
            );
        }
        let gid = editing.clone();
        body.push(
            h_flex()
                .flex_wrap()
                .gap(px(8.))
                .pt(px(4.))
                .child(
                    // Ink, not ember: ember is only "needs you" and Send (docs/COLOUR.md).
                    Button::new("group-go")
                        .small()
                        .outline()
                        .label(if editing.is_some() {
                            t!("connections-save")
                        } else {
                            t!("bot-group-make")
                        })
                        .on_click(cx.listener(|this, _, _, cx| this.save_group(cx))),
                )
                .child(
                    Button::new("group-cancel")
                        .small()
                        .ghost()
                        .label(t!("connections-cancel"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.grouping = None;
                            cx.notify();
                        })),
                )
                .child(div().flex_1())
                .when_some(gid, |el, gid| {
                    el.child(
                        Button::new("group-remove")
                            .small()
                            .ghost()
                            .destructive()
                            .label(if confirm {
                                t!("bot-group-remove-sure")
                            } else {
                                t!("bot-group-remove")
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let Some(g) = this.grouping.as_mut() else {
                                    return;
                                };
                                if !g.confirm_remove {
                                    g.confirm_remove = true;
                                } else {
                                    this.grouping = None;
                                    this.workspace
                                        .update(cx, |ws, cx| ws.group_remove(&gid, cx));
                                }
                                cx.notify();
                            })),
                    )
                })
                .into_any_element(),
        );
        v_flex()
            .id("bots-group-form")
            .test_support()
            .flex_1()
            .min_w_0()
            .h_full()
            .min_h_0()
            .overflow_y_scroll()
            .items_center()
            .child(
                v_flex()
                    .w_full()
                    .max_w(px(640.))
                    .px(self.form_margin())
                    .py(px(24.))
                    .gap(px(8.))
                    .children(body),
            )
            .into_any_element()
    }
}

/// A group's bots that are still here, in order.
fn members(ws: &Workspace, g: &Group) -> Vec<Bot> {
    g.members
        .iter()
        .filter_map(|m| ws.bot(m).cloned())
        .collect()
}

fn names(ws: &Workspace, ids: &[String]) -> Vec<String> {
    ids.iter()
        .filter_map(|id| ws.bot(id).map(|b| b.name.clone()))
        .collect()
}

/// "Quill", "Quill and Wren", "Quill, Wren and Juniper".
pub(super) fn and_list(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => t!("workers-list", some = rest.join(", "), last = last),
    }
}

/// A line as the list shows it: who said it, then what.
fn said_by(ws: &Workspace, l: &group::Line) -> String {
    let who = match &l.from {
        Speaker::You => t!("message-from-you"),
        Speaker::Bot(id) => ws
            .bot(id)
            .map_or_else(|| t!("bot-someone"), |b| b.name.clone()),
        Speaker::Trek => return super::plain(&l.text.shown()),
    };
    t!(
        "bot-group-said",
        who = who,
        text = super::plain(&l.text.shown())
    )
}

/// Who's at work in a group, in words for its row.
fn working_words(ws: &Workspace, g: &Group) -> String {
    let at: Vec<String> = g
        .outs
        .iter()
        .filter(|o| o.sent)
        .filter_map(|o| ws.bot(&o.bot).map(|b| b.name.clone()))
        .collect();
    match at.as_slice() {
        [] => t!("mark-working"),
        [one] => t!("bot-group-working", bot = one),
        more => t!("bot-group-many-work", bots = and_list(more)),
    }
}

/// Trek's own line in a group: what a guardrail held back, a bot that couldn't answer.
fn trek_note(i: usize, s: &str, cx: &App) -> AnyElement {
    div()
        .id(("group-note", i))
        .test_support()
        .w_full()
        .px(px(32.))
        .text_center()
        .text_size(to_rems(text::META))
        .text_color(cx.theme().muted_foreground)
        .child(SharedString::from(s.to_string()))
        .into_any_element()
}

/// Bots' characters overlapping, in a square of `size`: up to three.
pub(super) fn stack(bots: &[Bot], size: f32) -> AnyElement {
    match bots {
        [] => div().size(px(size)).flex_none().into_any_element(),
        [one] => avatar(one, size),
        _ => {
            let small = size * 0.62;
            let spots: &[(f32, f32)] = match bots.len() {
                2 => &[(0., size - small), (size - small, 0.)],
                _ => &[
                    (0., size - small),
                    (size - small, size - small),
                    (size * 0.19, 0.),
                ],
            };
            let mut el = div().relative().size(px(size)).flex_none();
            // The first sits in front: drawn last.
            for (b, (x, y)) in bots.iter().take(3).zip(spots.iter().copied()).rev() {
                el = el.child(
                    div()
                        .absolute()
                        .left(px(x))
                        .top(px(y))
                        .child(avatar(b, small)),
                );
            }
            el.into_any_element()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::and_list;

    #[test]
    fn names_are_listed_in_words() {
        assert_eq!(and_list(&[]), "");
        assert_eq!(and_list(&["Quill".into()]), "Quill");
        assert_eq!(and_list(&["Quill".into(), "Wren".into()]), "Quill and Wren");
        assert_eq!(
            and_list(&["Quill".into(), "Wren".into(), "Juniper".into()]),
            "Quill, Wren and Juniper"
        );
    }
}
