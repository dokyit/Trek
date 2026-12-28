//! Staff on the Bots page: the owner's bots working together. Requests are cards, newest first:
//! the lead on top with what was asked, and under it, on a line from it, each bot it asked, what
//! for, and how far that is: at work, waiting on whom or what, answered. What waits on the owner
//! is answered there. The Trail is every message between them, and everything Trek refused. The
//! rules are `trek_core::staff::bus`; `crate::workspace::bot_staff` carries them out.
//!
//! What a bot wrote for another is shown as text, never as markup; the lead's report to the owner
//! is drawn as any thread's answer is.

use super::group::{and_list, stack};
use super::portrait::{Mood, mood, portrait, tint};
use super::{
    BotsView, CHAT_W, Click, avatar, banner, caption, clock, count_badge, dot, one_line, plain,
    section,
};
use crate::scale::{radius, text, to_rems};
use crate::ui;
use crate::workspace::bot_staff::dollars;
use crate::workspace::{ThreadState, Workspace};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, Textarea};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, Selectable as _, Sizable as _, h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::collections::HashSet;
use trek_core::bots::{Bot, Platform, Status};
use trek_core::staff::bus::{self, ALL, LEAD_ROLE, LeadStage, Member, ROLES, Request, Stage, Task};
use trek_core::staff::trail::{Entry, Kind};
use trek_core::store::{Item, ToolStatus};
use trek_i18n::{Said, said, t};

/// Trail lines drawn at first, and more each time they're asked for.
const TRAIL_PAGE: usize = 60;
/// The size of a bot on a request, and of the lead over it.
const WORKER: f32 = 40.;
const LEAD: f32 = 52.;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Tab {
    #[default]
    Requests,
    Trail,
    Digest,
}

/// Who is on the staff, being chosen.
struct Choosing {
    picked: Vec<Member>,
    lead: Option<String>,
    error: Option<Said>,
    /// The bot whose role is being typed.
    naming: Option<String>,
}

/// What the Staff page has open.
#[derive(Default)]
pub(super) struct StaffPage {
    tab: Tab,
    choosing: Option<Choosing>,
    /// Requests and tasks opened (or, for the newest request, closed) by hand.
    toggled: HashSet<String>,
    /// The trail, for one request or one bot.
    only_request: Option<String>,
    only_bot: Option<String>,
    trail_shown: usize,
    /// Why the last message didn't go, or where the export went.
    note: Option<(Said, bool)>,
    /// The draft whose text was copied last.
    pub(super) copied: Option<String>,
}

impl StaffPage {
    /// Another bot was picked, or Staff itself.
    pub(super) fn leave(&mut self) {
        self.choosing = None;
        self.note = None;
    }

    /// Say `words` over the page.
    pub(super) fn say(&mut self, words: Said, failed: bool) {
        self.note = Some((words, failed));
    }
}

/// How one bot's part stands, as its row says it.
struct Standing {
    mood: Mood,
    mark: AnyElement,
    words: String,
    color: Hsla,
}

impl BotsView {
    /// Whether the page shows Staff.
    pub(super) fn shown_staff(&self, cx: &App) -> bool {
        self.hiring.is_none()
            && self.adding.is_none()
            && self.grouping.is_none()
            && !self.board
            && self.workspace.read(cx).bots.staff.open
    }

    /// What the composer says while Staff is shown.
    pub(super) fn staff_placeholder(&self, cx: &App) -> String {
        let ws = self.workspace.read(cx);
        match ws.staff().lead.as_deref().and_then(|l| ws.bot(l)) {
            Some(b) => t!("bot-ask-bot", bot = &b.name),
            None => t!("bot-ask-staff"),
        }
    }

    /// Send what's typed to the lead.
    pub(super) fn send_staff(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let typed = self.fields.message.read(cx).value().to_string();
        if typed.trim().is_empty() {
            return;
        }
        match self.workspace.update(cx, |ws, cx| ws.staff_ask(&typed, cx)) {
            Ok(_) => {
                self.staff.note = None;
                self.staff.tab = Tab::Requests;
                self.clear_message(window, cx);
            }
            Err(why) => self.staff.note = Some((why, true)),
        }
        cx.notify();
    }

    // ---------- the list ----------

    /// Staff's row, over the bots. `None` with no bot of Trek's own to lead it.
    pub(super) fn staff_row(&self, query: &str, cx: &Context<Self>) -> Option<AnyElement> {
        let ws = self.workspace.read(cx);
        if !ws.bots.bots.iter().any(|b| b.platform == Platform::Trek)
            || !(query.is_empty() || "staff".contains(query))
        {
            return None;
        }
        let theme = cx.theme().clone();
        let staff = ws.staff();
        let bots = members(ws);
        let waiting = ws.staff_needs_you();
        let open: Vec<&Request> = staff.requests.iter().filter(|r| r.open()).collect();
        let active = self.shown_staff(cx);
        let quiet = crate::ui::muted_in(active, cx);
        let (words, color) = if !staff.set_up() {
            (t!("bot-staff-pitch"), quiet)
        } else if staff.paused {
            (t!("sidebar-paused"), quiet)
        } else if waiting > 0 {
            (t!("bot-waiting-on-you"), crate::palette::needs_you_text(cx))
        } else if let Some(r) = open.last() {
            (
                one_line(&lead_words(ws, r), 60),
                crate::palette::working(cx),
            )
        } else {
            match staff.requests.last() {
                Some(r) if r.digest.is_some() => (one_line(&lead_words(ws, r), 60), quiet),
                Some(r) if !r.report.is_empty() => (one_line(&plain(&r.report), 80), quiet),
                Some(r) => (
                    (r.stopped.as_ref()).map_or_else(
                        || t!("bot-staff-nothing-yet"),
                        |why| why.shown().into_owned(),
                    ),
                    quiet,
                ),
                None => (t!("bot-staff-nothing-asked"), quiet),
            }
        };
        let last = staff.requests.last().map(|r| r.ended.unwrap_or(r.at));
        Some(
            h_flex()
                .id("staff-row")
                .test_support()
                .role(Role::Button)
                .aria_label(t!("bot-staff-row", words = &words))
                .flex_none()
                .mx(px(6.))
                .px(px(12.))
                .py(px(8.))
                .gap(px(12.))
                .rounded(px(crate::fluent::control(radius::BUTTON)))
                .cursor_pointer()
                .when(active, |el| el.bg(crate::ui::chosen_place(cx)))
                .when(!active, |el| {
                    el.hover(|s| s.bg(theme.foreground.opacity(0.035)))
                })
                .child(if bots.is_empty() {
                    div()
                        .size(px(48.))
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(
                            Icon::new(crate::assets::Lucide::Workflow)
                                .size(px(22.))
                                .text_color(quiet),
                        )
                        .into_any_element()
                } else {
                    stack(&bots, 48.)
                })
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
                                        .text_size(px(text::BODY))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child(t!("bot-staff")),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .truncate()
                                        .text_size(to_rems(text::META))
                                        .text_color(quiet)
                                        .when(!bots.is_empty(), |el| {
                                            el.child(t!("bot-group-size", count = bots.len()))
                                        }),
                                )
                                .when_some(last, |el, at| {
                                    el.child(
                                        div()
                                            .flex_none()
                                            .text_size(to_rems(text::META))
                                            .text_color(quiet)
                                            .child(clock(at)),
                                    )
                                }),
                        )
                        .child(
                            h_flex()
                                .gap(px(8.))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .truncate()
                                        .text_size(px(text::LABEL))
                                        .text_color(color)
                                        .child(words),
                                )
                                .when(waiting > 0, |el| {
                                    el.child(count_badge(waiting, Status::NeedsYou, false, cx))
                                }),
                        ),
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.board = false;
                    this.leave_for_another_bot();
                    this.workspace.update(cx, |ws, cx| ws.open_staff(cx));
                    cx.notify();
                }))
                .into_any_element(),
        )
    }

    // ---------- the page ----------

    pub(super) fn staff_view(&mut self, cx: &mut Context<Self>) -> AnyElement {
        if self.staff.choosing.is_some() {
            return self.staff_form(cx);
        }
        let (set_up, asked) = {
            let s = self.workspace.read(cx).staff();
            (s.set_up(), !s.requests.is_empty())
        };
        if !set_up && !asked {
            return self.staff_start(cx);
        }
        let header = self.staff_header(cx);
        let notices = self.staff_notices(cx);
        // Without a staff there's nobody to make a digest for.
        let tab = match self.staff.tab {
            Tab::Digest if !set_up => Tab::Requests,
            t => t,
        };
        let drafts = match tab {
            Tab::Requests => self.post_cards(cx),
            _ => vec![],
        };
        let mut body = if tab == Tab::Trail {
            self.staff_trail_rows(cx)
        } else if tab == Tab::Digest {
            self.digest_rows(cx)
        } else if asked {
            let requests: Vec<Request> = self
                .workspace
                .read(cx)
                .staff()
                .requests
                .iter()
                .rev()
                .cloned()
                .collect();
            requests
                .iter()
                .enumerate()
                .map(|(i, r)| self.request_card(i, r, cx))
                .collect()
        } else if drafts.is_empty() {
            vec![self.staff_hello(cx)]
        } else {
            vec![]
        };
        body.splice(0..0, drafts);
        let composer = (tab == Tab::Requests && set_up).then(|| self.staff_composer(cx));
        v_flex()
            .id("staff")
            .test_support()
            .flex_1()
            .min_w_0()
            .h_full()
            .child(header)
            .children(notices)
            .child(
                v_flex()
                    .id(match tab {
                        Tab::Requests => "staff-requests",
                        Tab::Trail => "staff-trail",
                        Tab::Digest => "staff-digest",
                    })
                    .test_support()
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .items_center()
                    .px(px(16.))
                    .py(px(16.))
                    .child(
                        v_flex()
                            .w_full()
                            .max_w(px(CHAT_W))
                            .gap(px(match tab {
                                Tab::Requests => 14.,
                                Tab::Trail => 2.,
                                Tab::Digest => 10.,
                            }))
                            .children(body),
                    ),
            )
            .children(composer)
            .into_any_element()
    }

    /// Nobody is on the staff yet.
    fn staff_start(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let size = if self.narrow() { 64. } else { 84. };
        let bots: Vec<Bot> = self
            .workspace
            .read(cx)
            .bots
            .bots
            .iter()
            .filter(|b| matches!(b.platform, Platform::Trek | Platform::GrokBot))
            .take(4)
            .cloned()
            .collect();
        v_flex()
            .id("staff-start")
            .test_support()
            .relative()
            .children(
                self.list_button(cx)
                    .map(|b| div().absolute().top(px(14.)).left(px(14.)).child(b)),
            )
            .flex_1()
            .min_w_0()
            .h_full()
            .items_center()
            .justify_center()
            .gap(px(12.))
            .px(px(24.))
            .child(
                h_flex().flex_wrap().justify_center().gap(px(6.)).children(
                    bots.iter()
                        .enumerate()
                        .map(|(i, b)| div().id(("staff-start-bot", i)).child(avatar(b, size))),
                ),
            )
            .child(
                div()
                    .text_center()
                    .text_size(px(text::DISPLAY_S))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(t!("bot-staff-headline")),
            )
            .child(
                div()
                    .max_w(px(440.))
                    .text_center()
                    .text_size(px(text::BODY))
                    .text_color(theme.muted_foreground)
                    .child(t!("bot-staff-how")),
            )
            .child(
                h_flex().pt(px(6.)).child(
                    Button::new("staff-choose")
                        .primary()
                        .label(t!("bot-digest-staff"))
                        .on_click(cx.listener(|this, _, _, cx| this.staff_choose(cx))),
                ),
            )
            .into_any_element()
    }

    /// A staff with nothing asked yet: who's on it, the lead over the others.
    fn staff_hello(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let ws = self.workspace.read(cx);
        let needing = ws.threads_calling();
        let staff = ws.staff();
        let lead = staff.lead.clone().unwrap_or_default();
        let tile = |b: &Bot, size: f32| {
            v_flex()
                .id(SharedString::from(format!("staff-who-{}", b.id)))
                .test_support()
                .w(px(size.max(132.)))
                .items_center()
                .gap(px(2.))
                .child(portrait(
                    &b.avatar(),
                    size,
                    mood(b, ws.bot_status(b, &needing), ws),
                    0,
                ))
                .child(
                    div()
                        .max_w_full()
                        .truncate()
                        .text_size(px(text::BODY))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(b.name.clone()),
                )
                .child(
                    div()
                        .max_w_full()
                        .truncate()
                        .text_size(to_rems(text::META))
                        .text_color(theme.muted_foreground)
                        .child(role_name(staff.role(&b.id).unwrap_or_default())),
                )
        };
        let name = ws.bot(&lead).map(|b| b.name.clone()).unwrap_or_default();
        let others: Vec<Bot> = members(ws).into_iter().filter(|b| b.id != lead).collect();
        v_flex()
            .id("staff-hello")
            .test_support()
            .w_full()
            .pt(px(32.))
            .items_center()
            .gap(px(8.))
            .children(ws.bot(&lead).map(|b| tile(b, 108.)))
            .child(
                div()
                    .w(px(1.))
                    .h(px(22.))
                    .bg(theme.foreground.opacity(0.16)),
            )
            .child(
                h_flex()
                    .flex_wrap()
                    .justify_center()
                    .items_start()
                    .gap(px(8.))
                    .children(others.iter().map(|b| tile(b, 76.))),
            )
            .child(
                div()
                    .pt(px(12.))
                    .max_w(px(420.))
                    .text_center()
                    .text_size(px(text::BODY))
                    .text_color(theme.muted_foreground)
                    .child(t!(
                        "bot-staff-hello",
                        lead = name,
                        bots = and_list(&others.iter().map(|b| b.name.clone()).collect::<Vec<_>>())
                    )),
            )
            .into_any_element()
    }

    fn staff_header(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let ws = self.workspace.read(cx);
        let staff = ws.staff();
        let bots = members(ws);
        let waiting = ws.staff_needs_you();
        let paused = staff.paused;
        let set_up = staff.set_up();
        let lead = staff
            .lead
            .as_deref()
            .and_then(|l| ws.bot(l))
            .map(|b| b.name.clone());
        let sub = match lead {
            Some(l) if set_up => t!("bot-staff-leads", lead = l, count = bots.len() - 1),
            _ => t!("bot-staff-no-lead"),
        };
        h_flex()
            .flex_none()
            .flex_wrap()
            .min_h(px(74.))
            .px(px(16.))
            .py(px(8.))
            .gap(px(8.))
            .border_b_1()
            .border_color(theme.foreground.opacity(0.06))
            .child(
                h_flex()
                    .flex_1()
                    .min_w(px(150.))
                    .gap(px(12.))
                    .children(self.list_button(cx))
                    .child(stack(&bots, 50.))
                    .child(
                        v_flex()
                            .min_w_0()
                            .child(
                                div()
                                    .text_size(px(text::TITLE))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(t!("bot-staff")),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .text_size(to_rems(text::META))
                                    .text_color(if waiting > 0 {
                                        crate::palette::needs_you_text(cx)
                                    } else {
                                        theme.muted_foreground
                                    })
                                    .child(match waiting {
                                        0 => sub,
                                        n => t!("bot-staff-waiting", count = n),
                                    }),
                            ),
                    ),
            )
            .child(
                h_flex()
                    .flex_none()
                    .max_w_full()
                    .flex_wrap()
                    .gap(px(6.))
                    .child(ui::segmented(
                        "staff-tab",
                        {
                            let mut tabs = vec![
                                (Tab::Requests, t!("managers-activity-requests")),
                                (Tab::Trail, t!("bot-trail")),
                            ];
                            if set_up {
                                tabs.push((Tab::Digest, t!("bot-digest")));
                            }
                            tabs
                        },
                        self.staff.tab,
                        {
                            let me = cx.entity().downgrade();
                            move |tab, window, cx| {
                                let _ = me.update(cx, |this, cx| {
                                    this.staff.tab = tab;
                                    if tab == Tab::Digest {
                                        this.digest_opened(window, cx);
                                    }
                                    this.staff.trail_shown = TRAIL_PAGE;
                                    this.workspace.update(cx, |ws, _| ws.logs_doubtful());
                                    cx.notify();
                                });
                            }
                        },
                        cx,
                    ))
                    .when(set_up, |el| {
                        el.child(
                            Button::new("staff-pause")
                                .small()
                                .outline()
                                .icon(Icon::new(if paused {
                                    crate::assets::Lucide::Play
                                } else {
                                    crate::assets::Lucide::Pause
                                }))
                                .label(if paused {
                                    t!("bot-staff-resume")
                                } else {
                                    t!("bot-staff-pause")
                                })
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.workspace
                                        .update(cx, |ws, cx| ws.staff_pause(!paused, cx));
                                })),
                        )
                    })
                    .child(
                        ui::icon_button(
                            "staff-settings",
                            gpui_kit::component::IconName::Ellipsis,
                            t!("bot-staff-settings"),
                        )
                        .on_click(cx.listener(|this, _, _, cx| this.staff_choose(cx))),
                    ),
            )
            .into_any_element()
    }

    /// Lines over the page: the pause, a day's limit reached, a message that didn't go.
    fn staff_notices(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut out = vec![];
        let altered = self.workspace.read(cx).staff().altered;
        let (paused, over) = {
            let ws = self.workspace.read(cx);
            let staff = ws.staff();
            let mut over: Vec<(String, String)> = vec![];
            if !staff.paused {
                for m in &staff.members {
                    if let Some(who) = ws.staff_over(&m.bot)
                        && !over.iter().any(|(w, _)| *w == who)
                        && let Some(why) = ws.staff_halted(&m.bot)
                    {
                        over.push((who, why.shown().into_owned()));
                    }
                }
            }
            (staff.paused, over)
        };
        if paused && altered {
            out.push(banner(
                "staff-paused",
                t!("bot-staff-altered"),
                None,
                true,
                cx,
            ));
        } else if paused {
            out.push(banner(
                "staff-paused",
                t!("bot-staff-paused-note"),
                None,
                false,
                cx,
            ));
        }
        for (i, (who, why)) in over.into_iter().enumerate() {
            let raise = Box::new(cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.workspace.update(cx, |ws, cx| ws.staff_raise(&who, cx))
            })) as Click;
            out.push(
                div()
                    .id(("staff-over", i))
                    .child(banner(
                        "staff-limit",
                        why,
                        Some((
                            t!("bot-staff-allow-more", amount = format!("${}", bus::RAISE)),
                            raise,
                        )),
                        false,
                        cx,
                    ))
                    .into_any_element(),
            );
        }
        if let Some((words, failed)) = self.staff.note.clone() {
            let close = Box::new(cx.listener(|this, _: &ClickEvent, _, cx| {
                this.staff.note = None;
                cx.notify();
            })) as Click;
            out.push(banner(
                "staff-note",
                words.shown().into_owned(),
                Some((t!("composer-dismiss"), close)),
                failed,
                cx,
            ));
        }
        out
    }

    // ---------- a request ----------

    /// One of the owner's requests: the lead with what was asked, each bot it asked, the report.
    fn request_card(&self, i: usize, r: &Request, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let muted = theme.muted_foreground;
        // The newest, and any under way, are open; older ones are a line until opened.
        let open = (i == 0 || r.open()) != self.staff.toggled.contains(&r.id);
        let ws = self.workspace.read(cx);
        let lead = ws.bot(&r.lead).cloned();
        let standing = lead_standing(ws, r, cx);
        let (done, all) = r.done();
        let thread = r
            .threads
            .get(&r.lead)
            .cloned()
            .filter(|t| ws.thread(t).is_some());
        let needs = thread
            .as_deref()
            .is_some_and(|t| ws.thread_state(t) == ThreadState::NeedsApproval);
        let asks = r.digest.is_some()
            && (r.tasks.iter()).any(|t| Workspace::staff_asks(t.held.as_deref()));
        // A digest is nobody's request: Trek made it, and hands it to one bot.
        let digest = r.digest.clone();
        let lead_name = match &digest {
            Some(_) => "Trek".into(),
            None => lead
                .as_ref()
                .map_or_else(|| t!("bot-someone"), |b| b.name.clone()),
        };
        let halted = r
            .stage
            .ne(&LeadStage::Over)
            .then(|| ws.staff_halted(&r.lead))
            .flatten()
            .is_some();
        let (rid, go, tid) = (r.id.clone(), r.id.clone(), r.id.clone());
        let top = h_flex()
            .id("request-top")
            .test_support()
            .role(Role::Button)
            .aria_label(match open {
                true => t!("bot-request-fold", request = one_line(&r.text, 80)),
                false => t!("bot-request-unfold", request = one_line(&r.text, 80)),
            })
            .w_full()
            .items_start()
            .gap(px(8.))
            .cursor_pointer()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(px(text::BODY))
                    .font_weight(FontWeight::SEMIBOLD)
                    .line_height(relative(1.4))
                    .when(!open, |el| el.truncate())
                    .child(if open {
                        r.text.clone()
                    } else {
                        one_line(&r.text, 120)
                    }),
            )
            .child(
                div()
                    .flex_none()
                    .pt(px(2.))
                    .text_size(to_rems(text::META))
                    .text_color(muted)
                    .child(clock(r.at)),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                if !this.staff.toggled.remove(&rid) {
                    this.staff.toggled.insert(rid.clone());
                }
                cx.notify();
            }));
        let card = v_flex()
            .id(SharedString::from(format!("request-{}", r.id)))
            .test_support()
            .w_full()
            .px(px(16.))
            .py(px(12.))
            .gap(px(12.))
            .rounded(px(crate::fluent::surface(radius::CARD)))
            .border_1()
            .border_color(theme.foreground.opacity(0.09))
            .child(match r.muse {
                true => v_flex()
                    .w_full()
                    .gap(px(4.))
                    .child(super::from_muse(ws, i, cx))
                    .child(top)
                    .into_any_element(),
                false => top.into_any_element(),
            });
        if !open {
            return card
                .gap(px(4.))
                .child(
                    h_flex()
                        .gap(px(6.))
                        .text_size(to_rems(text::META))
                        .text_color(muted)
                        .child(standing.mark)
                        .child(div().min_w_0().truncate().child(t!(
                            "bot-staff-line",
                            bot = &lead_name,
                            words = standing.words
                        ))),
                )
                .into_any_element();
        }
        let actions = h_flex()
            .flex_none()
            // Under the name at a narrow width, still at the right.
            .ml_auto()
            .gap(px(4.))
            .when_some(thread, |el, t| {
                el.child(
                    Button::new("lead-open")
                        .xsmall()
                        .map(|b| match needs {
                            true => ui::ember_button(b, cx),
                            false => b.ghost(),
                        })
                        .label(if needs {
                            t!("changes-review")
                        } else {
                            t!("toast-open-thread")
                        })
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.open_thread(t.clone(), cx)),
                        ),
                )
            })
            .when(r.cut_off && r.open() && !halted, |el| {
                el.child(
                    Button::new("request-go-on")
                        .xsmall()
                        .map(|b| ui::ember_button(b, cx))
                        .label(t!("bot-staff-go-on"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.workspace.update(cx, |ws, cx| ws.staff_go_on(&go, cx))
                        })),
                )
            })
            // A digest that waits for an OK has its own yes and no.
            .when(r.open() && !asks, |el| {
                el.child(
                    Button::new("request-stop")
                        .xsmall()
                        .ghost()
                        .label(t!("composer-stop"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.workspace.update(cx, |ws, cx| ws.staff_stop(&tid, cx))
                        })),
                )
            });
        if let Some(d) = digest {
            let made = match d.hidden {
                0 => t!("bot-digest-made"),
                n => t!("bot-digest-made-hidden", count = n),
            };
            let tasks: Vec<AnyElement> = (r.tasks.iter().enumerate())
                .map(|(n, t)| self.task_row(n, r, t, cx))
                .collect();
            return card
                .gap(px(6.))
                .child(
                    h_flex()
                        .w_full()
                        .flex_wrap()
                        .gap(px(8.))
                        .child(
                            div()
                                .id("digest-hidden")
                                .test_support()
                                .flex_1()
                                .min_w(px(150.))
                                .text_size(to_rems(text::META))
                                .text_color(muted)
                                .child(made),
                        )
                        .child(actions),
                )
                .children(tasks)
                .into_any_element();
        }
        let role = role_name(LEAD_ROLE);
        let count = (all > 0).then(|| t!("bot-staff-answered-of", done = done, all = all));
        let head = person_row(
            lead.as_ref(),
            LEAD,
            &lead_name,
            &role,
            standing,
            count,
            None,
            cx,
        );
        let tasks: Vec<AnyElement> = r
            .tasks
            .iter()
            .enumerate()
            .map(|(n, t)| self.task_row(n, r, t, cx))
            .collect();
        let report = (!r.report.is_empty()).then(|| {
            let md = self.answer(&format!("staff:{}", r.id), &r.report, cx);
            let wash = lead
                .as_ref()
                .map_or(theme.foreground, |b| tint(b, theme.foreground));
            div()
                .id("request-report")
                .test_support()
                .w_full()
                .px(px(12.))
                .py(px(8.))
                .rounded(px(crate::fluent::surface(radius::CARD)))
                .bg(wash.opacity(0.11))
                .child(crate::md::view(&md, None, None, px(text::BODY), cx))
                .into_any_element()
        });
        card.child(
            h_flex()
                .w_full()
                .flex_wrap()
                .gap(px(8.))
                .child(head)
                .child(actions),
        )
        .when(!tasks.is_empty(), |el| {
            // Everyone the lead asked hangs on one line from it.
            el.child(
                v_flex()
                    .w_full()
                    .mt(px(-8.))
                    .pl(px(LEAD / 2.))
                    .children(tasks),
            )
        })
        .children(report)
        .into_any_element()
    }

    /// One bot's part of a request, on the line from the lead.
    fn task_row(&self, n: usize, r: &Request, t: &Task, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let muted = theme.muted_foreground;
        let line = theme.foreground.opacity(0.16);
        let ws = self.workspace.read(cx);
        let bot = ws.bot(&t.to).cloned();
        let name = bot
            .as_ref()
            .map_or_else(|| t!("bot-someone"), |b| b.name.clone());
        let role = role_name(ws.staff().role(&t.to).unwrap_or_default());
        let asks =
            r.open() && Workspace::staff_asks(t.held.as_deref()) && t.stage == Stage::Waiting;
        let standing = task_standing(ws, r, t, cx);
        let thread = r
            .threads
            .get(&t.to)
            .cloned()
            .filter(|t| ws.thread(t).is_some());
        let state = thread.as_deref().map(|t| ws.thread_state(t));
        let needs = t.stage == Stage::Sent && state == Some(ThreadState::NeedsApproval);
        let halted = ws.staff_halted(&t.to).is_some();
        let lead = ws
            .bot(&r.lead)
            .map_or(t!("bot-staff-the-lead"), |b| b.name.clone());
        let digest = r.digest.is_some();
        let key = format!("{}/{}", r.id, t.id);
        let shown = asks || self.staff.toggled.contains(&key);
        let last = n + 1 == r.tasks.len();
        let (yes, no, skip) = (
            (r.id.clone(), t.id.clone()),
            (r.id.clone(), t.id.clone()),
            (r.id.clone(), t.id.clone()),
        );
        let gist = h_flex()
            .id("task-gist")
            .test_support()
            .role(Role::Button)
            .aria_label(match shown {
                true => t!("bot-task-fold", bot = &name),
                false => t!("bot-task-show", bot = &name),
            })
            .min_w_0()
            .gap(px(4.))
            .cursor_pointer()
            .text_size(px(text::LABEL))
            .text_color(theme.foreground.opacity(0.78))
            .hover(|s| s.text_color(theme.foreground))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .child(match (digest, t.answer.is_empty()) {
                        (true, true) => t!("bot-task-sent"),
                        (true, false) => one_line(&plain(&t.answer), 160),
                        _ => one_line(&plain(&t.text), 160),
                    }),
            )
            .child(
                Icon::new(if shown {
                    gpui_kit::component::IconName::ChevronDown
                } else {
                    gpui_kit::component::IconName::ChevronRight
                })
                .size(px(12.))
                .flex_none()
                .text_color(muted),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                if !this.staff.toggled.remove(&key) {
                    this.staff.toggled.insert(key.clone());
                }
                cx.notify();
            }))
            .into_any_element();
        let row = person_row(
            bot.as_ref(),
            WORKER,
            &name,
            &role,
            standing,
            None,
            (!asks).then_some(gist),
            cx,
        );
        let quote = |id: &'static str, label: String, words: &str| {
            v_flex()
                .id(id)
                .test_support()
                .w_full()
                .gap(px(2.))
                .px(px(12.))
                .py(px(8.))
                .rounded(px(crate::fluent::control(radius::BUTTON)))
                .bg(theme.foreground.opacity(0.04))
                .child(
                    div()
                        .text_size(to_rems(text::META))
                        .text_color(muted)
                        .child(label),
                )
                .child(
                    div()
                        .text_size(px(text::LABEL))
                        .line_height(relative(1.5))
                        .child(SharedString::from(words.to_string())),
                )
        };
        let actions = h_flex()
            .flex_none()
            // Under the name at a narrow width, still at the right.
            .ml_auto()
            .gap(px(4.))
            .when(asks && !halted, |el| {
                el.child(
                    Button::new("task-decline")
                        .xsmall()
                        .ghost()
                        .label(t!("bot-task-decline"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.workspace
                                .update(cx, |ws, cx| ws.staff_allow(&no.0, &no.1, false, cx))
                        })),
                )
                .child(
                    Button::new("task-allow")
                        .xsmall()
                        .map(|b| ui::ember_button(b, cx))
                        .label(t!("bot-task-send"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.workspace
                                .update(cx, |ws, cx| ws.staff_allow(&yes.0, &yes.1, true, cx))
                        })),
                )
            })
            .when_some(thread, |el, t| {
                el.child(
                    Button::new("task-open")
                        .xsmall()
                        .map(|b| match needs {
                            true => ui::ember_button(b, cx),
                            false => b.ghost(),
                        })
                        .label(if needs {
                            t!("changes-review")
                        } else {
                            t!("toast-open-thread")
                        })
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.open_thread(t.clone(), cx)),
                        ),
                )
            })
            .when(r.open() && t.stage == Stage::Sent && !halted, |el| {
                el.child(
                    ui::icon_button(
                        "task-skip",
                        crate::assets::Lucide::X,
                        t!("bot-task-skip", bot = &name),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.workspace
                            .update(cx, |ws, cx| ws.staff_skip(&skip.0, &skip.1, cx))
                    })),
                )
            });
        // The line from the lead, and the branch to this bot.
        let middle = 14. + WORKER / 2.;
        div()
            .id(SharedString::from(format!("task-{}", t.id)))
            .test_support()
            .relative()
            .w_full()
            .pt(px(12.))
            .when(digest, |el| el.pt(px(4.)))
            .when(!digest, |el| {
                el.pl(px(24.))
                    .child(
                        div()
                            .absolute()
                            .left_0()
                            .top_0()
                            .w(px(1.))
                            .map(|el| match last {
                                true => el.h(px(middle)),
                                false => el.bottom_0(),
                            })
                            .bg(line),
                    )
                    .child(
                        div()
                            .absolute()
                            .left_0()
                            .top(px(middle))
                            .w(px(18.))
                            .h(px(1.))
                            .bg(line),
                    )
            })
            .child(
                v_flex()
                    .w_full()
                    .gap(px(6.))
                    .child(
                        h_flex()
                            .w_full()
                            .flex_wrap()
                            .items_start()
                            .gap(px(8.))
                            .child(row)
                            .child(actions),
                    )
                    .when(shown, |el| {
                        el.child(quote(
                            "task-text",
                            match (digest, t.stage == Stage::Waiting) {
                                (true, true) => t!("bot-task-gets", bot = &name),
                                (true, false) => t!("bot-task-got", bot = &name),
                                _ => t!("bot-task-asks", bot = lead),
                            },
                            &t.text,
                        ))
                        .when(!t.answer.is_empty(), |el| {
                            el.child(quote(
                                "task-answer",
                                match t.outside {
                                    true => t!("bot-task-answered-outside", bot = &name),
                                    false => t!("bot-task-answered", bot = &name),
                                },
                                &t.answer,
                            ))
                        })
                    }),
            )
            .into_any_element()
    }

    fn staff_composer(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let ws = self.workspace.read(cx);
        let paused = ws.staff().paused;
        let (spent, limit) = ws.staff_money(ALL);
        let grok = members(ws)
            .iter()
            .any(|b| b.platform == Platform::GrokBot)
            .then(|| ws.staff_grok_hour().0);
        let (spent, limit) = (dollars(spent), dollars(limit));
        let today = match grok {
            Some(n) => t!(
                "bot-staff-today-grok",
                spent = spent,
                limit = limit,
                runs = n,
                most = bus::GROK_HOUR
            ),
            None => t!("bot-staff-today", spent = spent, limit = limit),
        };
        v_flex()
            .flex_none()
            .items_center()
            .px(px(16.))
            .pb(px(16.))
            .child(
                crate::composer::look::message_box(cx)
                    .id("staff-composer")
                    .test_support()
                    .max_w(px(CHAT_W))
                    .child(
                        crate::composer::look::message_field().child(
                            Textarea::new(&self.fields.message)
                                .aria_label(t!("bot-ask-staff"))
                                .appearance(false)
                                .text_size(px(text::BODY)),
                        ),
                    )
                    .child(
                        h_flex()
                            .gap(px(6.))
                            .child(
                                div()
                                    .id("staff-today")
                                    .test_support()
                                    .flex_1()
                                    .min_w_0()
                                    .px(px(4.))
                                    .text_size(to_rems(text::META))
                                    .text_color(theme.muted_foreground)
                                    .child(today),
                            )
                            .child(
                                Button::new("staff-send")
                                    .with_size(px(crate::composer::look::CONTROL))
                                    .with_icon_size(px(crate::composer::look::CONTROL_GLYPH))
                                    .map(|b| ui::send_button(b, self.wrote_nothing(cx), cx))
                                    .icon(
                                        Icon::new(gpui_kit::component::IconName::ArrowUp)
                                            .size(px(16.)),
                                    )
                                    .accessibility_label(t!("keys-send"))
                                    .tooltip(t!("keys-send"))
                                    .disabled(paused)
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.send_staff(window, cx)
                                    })),
                            ),
                    ),
            )
            .into_any_element()
    }

    // ---------- the trail ----------

    fn staff_trail_rows(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        // Read in the background: it draws again once it's here.
        let Some(read) = self.workspace.update(cx, |ws, cx| ws.staff_trail(cx)) else {
            return vec![caption(t!("connections-reading"), cx)];
        };
        let (entries, integrity) = &*read;
        let ws = self.workspace.read(cx);
        let mut out: Vec<AnyElement> = vec![];
        // Whose lines, and which request's.
        let requests: Vec<(String, String)> = ws
            .staff()
            .requests
            .iter()
            .rev()
            .map(|r| (r.id.clone(), one_line(&r.text, 48)))
            .collect();
        let mut who: Vec<(String, String)> = vec![];
        for e in entries {
            for (id, name) in [(&e.from, &e.from_name), (&e.to, &e.to_name)] {
                if !id.is_empty()
                    && id != "you"
                    && id != "trek"
                    && !who.iter().any(|(w, _)| w == id)
                {
                    who.push((id.clone(), name.clone()));
                }
            }
        }
        let shown: Vec<&Entry> = entries
            .iter()
            .filter(|e| {
                self.staff
                    .only_request
                    .as_ref()
                    .is_none_or(|r| e.request == *r)
                    && self
                        .staff
                        .only_bot
                        .as_ref()
                        .is_none_or(|b| e.from == *b || e.to == *b)
            })
            .collect();
        out.push(
            h_flex()
                .flex_wrap()
                .gap(px(6.))
                .pb(px(8.))
                .child(self.trail_filter(
                    "trail-request",
                    t!("bot-trail-all-requests"),
                    requests,
                    self.staff.only_request.clone(),
                    |page, id| page.only_request = id,
                    cx,
                ))
                .child(self.trail_filter(
                    "trail-bot",
                    t!("bot-trail-everyone"),
                    who,
                    self.staff.only_bot.clone(),
                    |page, id| page.only_bot = id,
                    cx,
                ))
                .child(div().flex_1())
                .child(
                    Button::new("trail-export")
                        .small()
                        .ghost()
                        .label(t!("bot-trail-export"))
                        .disabled(entries.is_empty())
                        .on_click(cx.listener(|this, _, _, cx| {
                            let saved = this.workspace.update(cx, |ws, cx| ws.staff_export(cx));
                            cx.spawn(async move |this, cx| {
                                let note = match saved.await {
                                    Ok(path) => (
                                        said!("bot-trail-saved", path = path.display().to_string()),
                                        false,
                                    ),
                                    Err(e) => {
                                        (said!("bot-trail-not-saved", error = Said::of(&e)), true)
                                    }
                                };
                                let _ = this.update(cx, |this, cx| {
                                    this.staff.note = Some(note);
                                    cx.notify();
                                });
                            })
                            .detach();
                        })),
                )
                .into_any_element(),
        );
        if let Some(words) = crate::settings_view::password_managers::integrity_line(integrity) {
            out.push(
                div()
                    .id("trail-integrity")
                    .test_support()
                    .pb(px(8.))
                    .text_size(px(text::LABEL))
                    .text_color(crate::palette::failed(cx))
                    .child(words)
                    .into_any_element(),
            );
        }
        if shown.is_empty() {
            out.push(caption(
                if entries.is_empty() {
                    t!("bot-trail-empty")
                } else {
                    t!("bot-trail-no-match")
                },
                cx,
            ));
        }
        let most = self.staff.trail_shown.max(TRAIL_PAGE);
        let mut day = None;
        for (i, e) in shown.iter().take(most).enumerate() {
            if let Some(d) = super::local_day(e.at)
                && day != Some(d)
            {
                day = Some(d);
                out.push(super::day_divider(d, cx));
            }
            let key = format!("trail/{}/{}", e.at, e.task);
            let open = self.staff.toggled.contains(&key);
            out.push(self.trail_row(i, e, key, open, cx));
        }
        if shown.len() > most {
            out.push(
                h_flex()
                    .pt(px(8.))
                    .justify_center()
                    .child(
                        Button::new("trail-more")
                            .small()
                            .ghost()
                            .label(t!("bot-trail-earlier"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.staff.trail_shown = most + TRAIL_PAGE;
                                cx.notify();
                            })),
                    )
                    .into_any_element(),
            );
        }
        out
    }

    fn trail_filter(
        &self,
        id: &'static str,
        all: String,
        options: Vec<(String, String)>,
        current: Option<String>,
        set: fn(&mut StaffPage, Option<String>),
        cx: &Context<Self>,
    ) -> AnyElement {
        let now = current
            .as_ref()
            .and_then(|c| options.iter().find(|(id, _)| id == c))
            .map_or(all.clone(), |(_, name)| one_line(name, 28));
        let me = cx.entity().downgrade();
        Button::new(id)
            .small()
            .outline()
            .label(now)
            .dropdown_caret(true)
            .dropdown_menu(move |mut menu, _, _| {
                let pick = |to: Option<String>| {
                    let me = me.clone();
                    move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                        let _ = me.update(cx, |this, cx| {
                            set(&mut this.staff, to.clone());
                            cx.notify();
                        });
                    }
                };
                menu = menu.item(
                    PopupMenuItem::new(all.clone())
                        .checked(current.is_none())
                        .on_click(pick(None)),
                );
                for (id, name) in &options {
                    menu = menu.item(
                        PopupMenuItem::new(name.clone())
                            .checked(current.as_ref() == Some(id))
                            .on_click(pick(Some(id.clone()))),
                    );
                }
                menu
            })
            .into_any_element()
    }

    fn trail_row(
        &self,
        i: usize,
        e: &Entry,
        key: String,
        open: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        let muted = theme.muted_foreground;
        let stopped = matches!(e.kind, Kind::Refused | Kind::Failed | Kind::Declined);
        let (from, to) = (
            trail_name(&e.from, &e.from_name),
            trail_name(&e.to, &e.to_name),
        );
        let route = match (from.is_empty(), to.is_empty()) {
            (false, false) => t!("bot-trail-route", from = from, to = to),
            (false, true) => from,
            (true, false) => to,
            (true, true) => String::new(),
        };
        let words = match (e.text.is_empty(), e.why.is_empty()) {
            (false, false) if !open => {
                format!("{} {}", one_line(&e.why, 200), one_line(&e.text, 200))
            }
            (_, false) => e.why.clone(),
            _ if open => e.text.clone(),
            _ => one_line(&e.text, 240),
        };
        h_flex()
            .id(("trail-row", i))
            .test_support()
            .role(Role::Button)
            .aria_label(t!(
                "bot-trail-line",
                kind = kind_name(e.kind),
                route = &route,
                words = &words
            ))
            .w_full()
            .items_start()
            .gap(px(8.))
            .px(px(8.))
            .py(px(6.))
            .rounded(px(crate::fluent::control(radius::BUTTON)))
            .cursor_pointer()
            .hover(|s| s.bg(theme.foreground.opacity(0.035)))
            .child(
                div()
                    .flex_none()
                    .w(px(38.))
                    .pt(px(1.)) // scale: ok, sits on its line's baseline
                    .text_size(to_rems(text::META))
                    .text_color(muted)
                    .child(time(e.at)),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(2.))
                    .child(
                        h_flex()
                            .flex_wrap()
                            .gap(px(6.))
                            .text_size(px(text::LABEL))
                            .child(
                                div()
                                    .flex_none()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .when(stopped, |el| el.text_color(crate::palette::failed(cx)))
                                    .child(kind_name(e.kind)),
                            )
                            .child(div().min_w_0().text_color(muted).child(route))
                            .when(e.trust == "outside", |el| {
                                el.child(
                                    div()
                                        .flex_none()
                                        .px(px(6.))
                                        .rounded(px(radius::TAG))
                                        .bg(theme.foreground.opacity(0.06))
                                        .text_size(to_rems(text::META))
                                        .text_color(muted)
                                        .child(t!("bot-trail-outside")),
                                )
                            }),
                    )
                    .when(!words.is_empty(), |el| {
                        el.child(
                            div()
                                .text_size(px(text::LABEL))
                                .line_height(relative(1.45))
                                .text_color(theme.foreground.opacity(0.8))
                                .when(!open, |el| el.truncate())
                                .child(SharedString::from(words)),
                        )
                    })
                    .when(open && !e.why.is_empty() && !e.text.is_empty(), |el| {
                        el.child(
                            div()
                                .text_size(px(text::LABEL))
                                .line_height(relative(1.45))
                                .text_color(muted)
                                .child(SharedString::from(e.text.clone())),
                        )
                    }),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                if !this.staff.toggled.remove(&key) {
                    this.staff.toggled.insert(key.clone());
                }
                cx.notify();
            }))
            .into_any_element()
    }

    // ---------- who is on it ----------

    /// Choose the staff, or change it.
    pub(super) fn staff_choose(&mut self, cx: &mut Context<Self>) {
        let staff = self.workspace.read(cx).staff();
        self.staff.choosing = Some(Choosing {
            picked: staff.members.clone(),
            lead: staff.lead.clone(),
            error: None,
            naming: None,
        });
        cx.notify();
    }

    fn staff_form(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let muted = theme.muted_foreground;
        let Some(c) = self.staff.choosing.as_ref() else {
            return div().into_any_element();
        };
        let (picked, lead, error) = (c.picked.clone(), c.lead.clone(), c.error.clone());
        let ws = self.workspace.read(cx);
        let editing = ws.staff().set_up();
        let all = ws.staff_money(ALL);
        let bots: Vec<(Bot, Option<Said>, (f64, f64))> = ws
            .bots
            .bots
            .iter()
            .filter(|b| matches!(b.platform, Platform::Trek | Platform::GrokBot))
            .map(|b| (b.clone(), ws.staff_cant_join(b), ws.staff_money(&b.id)))
            .collect();
        let can = bots.iter().filter(|(_, cant, _)| cant.is_none()).count();
        let mut body: Vec<AnyElement> = vec![
            div()
                .text_size(px(text::DISPLAY_S))
                .font_weight(FontWeight::SEMIBOLD)
                .child(if editing {
                    t!("bot-staff-current")
                } else {
                    t!("bot-digest-staff")
                })
                .into_any_element(),
            caption(t!("bot-staff-choose-note"), cx),
            section(t!("sidebar-bots"), cx),
        ];
        if can < 2 {
            body.push(caption(t!("bot-staff-needs-two"), cx));
        }
        for (i, (b, cant, (spent, limit))) in bots.iter().enumerate() {
            let member = picked.iter().find(|m| m.bot == b.id);
            let on = member.is_some();
            let leads = lead.as_deref() == Some(&b.id);
            let blocked = cant.is_some() && !on;
            let trek = b.platform == Platform::Trek;
            let detail = match cant {
                Some(why) => why.shown().into_owned(),
                None if on && editing && trek => {
                    t!(
                        "bot-staff-today",
                        spent = dollars(*spent),
                        limit = dollars(*limit)
                    )
                }
                None if !trek => t!("bot-staff-routine"),
                None => role_name(&b.role()),
            };
            let bid = b.id.clone();
            let own = b.role();
            body.push(
                h_flex()
                    .id(("staff-pick", i))
                    .test_support()
                    .role(Role::CheckBox)
                    .aria_label(match on {
                        true => t!("bot-staff-on-it", bot = &b.name),
                        false => b.name.clone(),
                    })
                    .flex_wrap()
                    .gap(px(8.))
                    .px(px(12.))
                    .py(px(8.))
                    .rounded(px(crate::fluent::surface(radius::CARD)))
                    .border_1()
                    .border_color(theme.foreground.opacity(if on { 0.45 } else { 0.08 }))
                    .when(!blocked, |el| {
                        el.cursor_pointer()
                            .hover(|s| s.bg(theme.foreground.opacity(0.035)))
                    })
                    .when(blocked, |el| el.opacity(0.6))
                    .child(
                        h_flex()
                            .flex_1()
                            .min_w(px(180.))
                            .gap(px(12.))
                            .child(avatar(b, 36.))
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .child(
                                        div()
                                            .truncate()
                                            .text_size(px(text::BODY))
                                            .font_weight(FontWeight::MEDIUM)
                                            .child(b.name.clone()),
                                    )
                                    .child(
                                        div()
                                            .when(cant.is_none(), |el| el.truncate())
                                            .text_size(to_rems(text::META))
                                            .text_color(muted)
                                            .child(detail),
                                    ),
                            ),
                    )
                    .when_some(member.cloned(), |el, m| {
                        let lid = b.id.clone();
                        el.child(
                            h_flex()
                                .flex_none()
                                .gap(px(6.))
                                .child(self.role_picker(i, &m, leads, &own, cx))
                                .when(trek, |el| {
                                    el.child(
                                        Button::new(("staff-lead", i))
                                            .xsmall()
                                            .map(|b| if leads { b.outline() } else { b.ghost() })
                                            .selected(leads)
                                            .label(if leads {
                                                t!("bot-lead")
                                            } else {
                                                t!("bot-group-make-lead")
                                            })
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                cx.stop_propagation();
                                                if let Some(c) = this.staff.choosing.as_mut() {
                                                    c.lead = Some(lid.clone());
                                                    c.error = None;
                                                }
                                                cx.notify();
                                            })),
                                    )
                                })
                                .child(
                                    Icon::new(crate::assets::Lucide::Check)
                                        .size(px(15.))
                                        .text_color(theme.foreground),
                                ),
                        )
                    })
                    .when(!on && !blocked, |el| {
                        el.child(crate::ui::check_mark(false, None, cx))
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if blocked {
                            return;
                        }
                        let ws = this.workspace.read(cx);
                        let Some(b) = ws.bot(&bid).cloned() else {
                            return;
                        };
                        let Some(c) = this.staff.choosing.as_mut() else {
                            return;
                        };
                        c.error = None;
                        if let Some(at) = c.picked.iter().position(|m| m.bot == bid) {
                            c.picked.remove(at);
                            if c.lead.as_ref() == Some(&bid) {
                                c.lead = None;
                            }
                        } else {
                            c.picked.push(Member {
                                bot: bid.clone(),
                                role: first_role(&b),
                            });
                            // The first of Trek's own picked leads, until another is made to.
                            if c.lead.is_none() && b.platform == Platform::Trek {
                                c.lead = Some(bid.clone());
                            }
                        }
                        cx.notify();
                    }))
                    .into_any_element(),
            );
        }
        body.push(section(t!("bot-staff-limits"), cx));
        let limits = t!(
            "bot-staff-limits-note",
            each = dollars(bus::BOT_DAY),
            all = dollars(bus::STAFF_DAY),
            runs = bus::GROK_HOUR
        );
        body.push(caption(
            match editing {
                true => format!(
                    "{limits} {}",
                    t!(
                        "bot-staff-limits-today",
                        spent = dollars(all.0),
                        limit = dollars(all.1)
                    )
                ),
                false => limits,
            },
            cx,
        ));
        if let Some(e) = error {
            body.push(
                div()
                    .id("staff-error")
                    .test_support()
                    .text_size(px(text::LABEL))
                    .text_color(crate::palette::failed(cx))
                    .child(e.shown().into_owned())
                    .into_any_element(),
            );
        }
        body.push(
            h_flex()
                .gap(px(8.))
                .pt(px(6.))
                .child(
                    Button::new("staff-save")
                        .small()
                        .outline()
                        .label(if editing {
                            t!("connections-save")
                        } else {
                            t!("bot-staff-start")
                        })
                        .on_click(cx.listener(|this, _, _, cx| this.staff_save_form(cx))),
                )
                .child(
                    Button::new("staff-cancel")
                        .small()
                        .ghost()
                        .label(t!("connections-cancel"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.staff.choosing = None;
                            cx.notify();
                        })),
                )
                .into_any_element(),
        );
        v_flex()
            .id("staff-form")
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

    fn role_picker(
        &self,
        i: usize,
        m: &Member,
        leads: bool,
        own: &str,
        cx: &Context<Self>,
    ) -> AnyElement {
        if leads {
            return div()
                .px(px(8.))
                .text_size(px(text::LABEL))
                .text_color(cx.theme().muted_foreground)
                .child(role_name(LEAD_ROLE))
                .into_any_element();
        }
        let naming = self.staff.choosing.as_ref().and_then(|c| c.naming.as_ref());
        if naming == Some(&m.bot) {
            return h_flex()
                .id("staff-role-typed")
                .test_support()
                .gap(px(4.))
                // A press in it writes its role; the row's own press takes the bot off the staff.
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(
                    div()
                        .w(px(140.))
                        .child(Input::new(&self.fields.staff_role).xsmall()),
                )
                .child(
                    Button::new("staff-role-use")
                        .xsmall()
                        .outline()
                        .label(t!("bot-staff-role-use"))
                        .on_click(cx.listener(|this, _, _, cx| this.role_typed(cx))),
                )
                .into_any_element();
        }
        let mut roles: Vec<String> = ROLES.iter().map(|r| r.to_string()).collect();
        for r in [own, &m.role] {
            let r = r.trim();
            if !r.is_empty() && r != LEAD_ROLE && !roles.iter().any(|x| x == r) {
                roles.insert(0, r.to_string());
            }
        }
        let (me, bid, now) = (cx.entity().downgrade(), m.bot.clone(), m.role.clone());
        Button::new(("staff-role", i))
            .xsmall()
            .ghost()
            .label(one_line(&role_name(&m.role), 28))
            .tooltip(t!("bot-staff-role"))
            .dropdown_caret(true)
            .dropdown_menu(move |mut menu, _, _| {
                for r in &roles {
                    let (me, bid, role) = (me.clone(), bid.clone(), r.clone());
                    menu = menu.item(
                        PopupMenuItem::new(role_name(r))
                            .checked(*r == now)
                            .on_click(move |_, _, cx| {
                                let _ = me.update(cx, |this, cx| {
                                    if let Some(m) =
                                        this.staff.choosing.as_mut().and_then(|c| {
                                            c.picked.iter_mut().find(|m| m.bot == bid)
                                        })
                                    {
                                        m.role = role.clone();
                                    }
                                    cx.notify();
                                });
                            }),
                    );
                }
                let (me, bid, now) = (me.clone(), bid.clone(), now.clone());
                menu.separator()
                    .item(PopupMenuItem::new(t!("bot-staff-role-own")).on_click(
                        move |_, window, cx| {
                            let _ = me.update(cx, |this, cx| {
                                this.role_typed(cx);
                                if let Some(c) = this.staff.choosing.as_mut() {
                                    c.naming = Some(bid.clone());
                                }
                                this.fields.staff_role.update(cx, |s, cx| {
                                    s.set_value(now.clone(), window, cx);
                                    s.focus(window, cx);
                                    // Typing takes the place of the name it had.
                                    s.select_all(window, cx);
                                });
                                cx.notify();
                            });
                        },
                    ))
            })
            .into_any_element()
    }

    /// Take the role being typed, if one is. Left empty, it stays what it was.
    pub(super) fn role_typed(&mut self, cx: &mut Context<Self>) {
        let typed = bus::role_named(&self.fields.staff_role.read(cx).value());
        let Some(c) = self.staff.choosing.as_mut() else {
            return;
        };
        let Some(bot) = c.naming.take() else { return };
        if let (Some(role), Some(m)) = (typed, c.picked.iter_mut().find(|m| m.bot == bot)) {
            m.role = role;
        }
        cx.notify();
    }

    fn staff_save_form(&mut self, cx: &mut Context<Self>) {
        self.role_typed(cx);
        let Some(c) = self.staff.choosing.as_ref() else {
            return;
        };
        let (mut picked, lead) = (c.picked.clone(), c.lead.clone().unwrap_or_default());
        // Whoever led before and doesn't now is called by its own role again.
        for m in &mut picked {
            if m.bot != lead
                && m.role == LEAD_ROLE
                && let Some(b) = self.workspace.read(cx).bot(&m.bot)
            {
                m.role = first_role(b);
            }
        }
        let set = self
            .workspace
            .update(cx, |ws, cx| ws.staff_set(&lead, picked, cx));
        match set {
            Ok(()) => {
                self.staff.choosing = None;
                self.named_for = None;
            }
            Err(why) => {
                if let Some(c) = self.staff.choosing.as_mut() {
                    c.error = Some(why);
                }
            }
        }
        cx.notify();
    }
}

/// The role a bot has on the staff until another is picked: its own, or hands.
pub(crate) fn first_role(b: &Bot) -> String {
    match b.role().trim() {
        "" | LEAD_ROLE => ROLES[ROLES.len() - 1].to_string(),
        r => r.to_string(),
    }
}

/// A role as the page says it ([`bus::role_said`]).
pub(super) fn role_name(value: &str) -> String {
    bus::role_said(value).shown().into_owned()
}

/// Who a line of the trail names: the owner in their language, a bot as it was called then.
fn trail_name(id: &str, saved: &str) -> String {
    match (id, saved) {
        ("you", by) if by == said!("bot-log-you-for-muse").as_str() => {
            t!("bot-log-you-for-muse")
        }
        ("you", _) => t!("message-from-you"),
        _ => saved.to_string(),
    }
}

fn kind_name(kind: Kind) -> String {
    match kind {
        Kind::Request => t!("bot-trail-asked"),
        Kind::Task => t!("bot-trail-task"),
        Kind::Answer => t!("bot-trail-answer"),
        Kind::Report => t!("bot-trail-report"),
        Kind::Refused => t!("bot-trail-refused"),
        Kind::Allowed => t!("bot-trail-allowed"),
        Kind::Declined => t!("bot-trail-declined"),
        Kind::Failed => t!("bot-trail-failed"),
        Kind::Limit => t!("bot-trail-limit"),
        Kind::Paused => t!("sidebar-paused"),
        Kind::Resumed => t!("bot-trail-resumed"),
        Kind::Changed => t!("bot-trail-changed"),
        Kind::Altered => t!("bot-trail-changed-outside"),
    }
}

/// The staff's bots that are still here, the lead first.
fn members(ws: &Workspace) -> Vec<Bot> {
    let staff = ws.staff();
    let mut out: Vec<Bot> = staff
        .members
        .iter()
        .filter_map(|m| ws.bot(&m.bot).cloned())
        .collect();
    out.sort_by_key(|b| Some(&b.id) != staff.lead.as_ref());
    out
}

/// A clock time, whatever the day.
fn time(ms: i64) -> String {
    use chrono::TimeZone as _;
    chrono::Local
        .timestamp_millis_opt(ms)
        .single()
        .map(|t| t.format("%H:%M").to_string())
        .unwrap_or_default()
}

/// What `thread` is doing right now, in its running tool's own words.
fn doing(ws: &Workspace, thread: &str) -> Option<String> {
    ws.bot_transcript(thread)
        .iter()
        .rev()
        .find_map(|it| match it {
            Item::Tool {
                title,
                status: ToolStatus::Running,
                ..
            } => Some(one_line(title, 60)),
            _ => None,
        })
}

/// What the lead is on, in words: who it waits for, while it waits.
fn lead_words(ws: &Workspace, r: &Request) -> String {
    if let Some(why) = &r.stopped {
        return why.shown().into_owned();
    }
    if r.digest.is_some() && !r.open() {
        let t = r.tasks.first();
        return match t.filter(|t| t.stage == Stage::Answered) {
            Some(t) => {
                let name = ws
                    .bot(&t.to)
                    .map_or_else(|| t!("bot-someone"), |b| b.name.clone());
                t!("bot-task-answered", bot = name)
            }
            None => t!("bot-staff-nobody-answered"),
        };
    }
    if !r.open() {
        return t!("bot-staff-reported-back");
    }
    if r.cut_off {
        return t!("bot-staff-cut-off");
    }
    if ws.staff().paused {
        return t!("sidebar-paused");
    }
    if ws.staff_over(&r.lead).is_some() {
        return t!("bot-staff-at-limit");
    }
    if let Some(why) = &r.held {
        return why.shown().into_owned();
    }
    match r.stage {
        LeadStage::Asked => {
            let mut on: Vec<String> = vec![];
            for t in r.tasks.iter().filter(|t| !t.stage.over()) {
                let name = ws
                    .bot(&t.to)
                    .map_or_else(|| t!("bot-some-bot"), |b| b.name.clone());
                if !on.contains(&name) {
                    on.push(name);
                }
            }
            t!("bot-staff-waiting-on", bots = and_list(&on))
        }
        _ if r.heard() => t!("bot-staff-reading"),
        _ if r.tasks.is_empty() => t!("bot-staff-planning"),
        _ => t!("bot-staff-handing-out"),
    }
}

fn quiet_mark(icon: crate::assets::Lucide, cx: &App) -> AnyElement {
    Icon::new(icon)
        .size(px(11.))
        .text_color(cx.theme().muted_foreground)
        .into_any_element()
}

fn busy_mark(cx: &App) -> AnyElement {
    Spinner::new()
        .xsmall()
        .color(crate::palette::working(cx))
        .into_any_element()
}

fn lead_standing(ws: &Workspace, r: &Request, cx: &App) -> Standing {
    let muted = cx.theme().muted_foreground;
    let words = lead_words(ws, r);
    let thread = r.threads.get(&r.lead);
    let asks = thread.and_then(|t| ws.bot_thread_asks(t));
    if r.stopped.is_some() {
        return Standing {
            mood: Mood::Sad,
            mark: quiet_mark(crate::assets::Lucide::CircleSlash, cx),
            words,
            color: muted,
        };
    }
    if !r.open() {
        return Standing {
            mood: Mood::Happy,
            mark: dot(crate::palette::emerald(cx)),
            words,
            color: muted,
        };
    }
    if r.cut_off || asks.is_some() {
        return Standing {
            mood: Mood::Alert,
            mark: dot(crate::palette::needs_you(cx)),
            words: asks.map_or(words, |a| t!("bot-needs-you", ask = one_line(&a, 60))),
            color: crate::palette::needs_you_text(cx),
        };
    }
    if ws.staff_halted(&r.lead).is_some() || r.held.is_some() {
        return Standing {
            mood: Mood::Resting,
            mark: quiet_mark(crate::assets::Lucide::Pause, cx),
            words,
            color: muted,
        };
    }
    if r.stage == LeadStage::Asked {
        return Standing {
            mood: Mood::Idle,
            mark: quiet_mark(crate::assets::Lucide::Clock, cx),
            words,
            color: muted,
        };
    }
    Standing {
        mood: Mood::Thinking,
        mark: busy_mark(cx),
        words,
        color: crate::palette::working(cx),
    }
}

fn task_standing(ws: &Workspace, r: &Request, t: &Task, cx: &App) -> Standing {
    let muted = cx.theme().muted_foreground;
    let rest = |icon, words: String| Standing {
        mood: Mood::Resting,
        mark: quiet_mark(icon, cx),
        words,
        color: muted,
    };
    let needs = |words: String| Standing {
        mood: Mood::Alert,
        mark: dot(crate::palette::needs_you(cx)),
        words,
        color: crate::palette::needs_you_text(cx),
    };
    match &t.stage {
        Stage::Answered => Standing {
            mood: Mood::Happy,
            mark: dot(crate::palette::emerald(cx)),
            words: match t.outside {
                true => t!("bot-task-done-outside"),
                false => t!("bot-task-done"),
            },
            color: muted,
        },
        Stage::Failed(why) => Standing {
            mood: Mood::Sad,
            mark: quiet_mark(crate::assets::Lucide::CircleSlash, cx),
            words: t!("bot-task-failed", why = why.shown()),
            color: muted,
        },
        _ if !r.open() => rest(
            crate::assets::Lucide::CircleSlash,
            t!("bot-task-unfinished"),
        ),
        _ if ws.staff().paused => rest(crate::assets::Lucide::Pause, t!("sidebar-paused")),
        _ if r.cut_off => rest(crate::assets::Lucide::Pause, t!("bot-task-cut-off")),
        Stage::Waiting => {
            if Workspace::staff_asks(t.held.as_deref()) {
                return needs(
                    t.held
                        .as_ref()
                        .map(|why| why.shown().into_owned())
                        .unwrap_or_default(),
                );
            }
            // The line over the page says how much, and allows more.
            let why = match ws.staff_over(&t.to) {
                Some(_) => Some(t!("bot-staff-at-limit")),
                None => t.held.as_ref().map(|why| why.shown().into_owned()),
            };
            let icon = match why.is_some() {
                true => crate::assets::Lucide::Pause,
                false => crate::assets::Lucide::Clock,
            };
            rest(icon, why.unwrap_or_else(|| t!("bot-task-next")))
        }
        Stage::Sent => {
            let thread = r.threads.get(&t.to).cloned();
            if let Some(asks) = thread.as_deref().and_then(|t| ws.bot_thread_asks(t)) {
                return needs(t!("bot-needs-you", ask = one_line(&asks, 60)));
            }
            let outside = t.event.is_some();
            let words = if outside {
                t!("bot-task-on-grok")
            } else {
                match thread.as_deref().and_then(|t| doing(ws, t)) {
                    Some(d) => t!("bot-task-doing", doing = d),
                    None => t!("mark-working"),
                }
            };
            Standing {
                mood: Mood::Working,
                mark: busy_mark(cx),
                words,
                color: crate::palette::working(cx),
            }
        }
    }
}

/// A bot on a request: its character in the mood of its part, its name and role, how it stands.
#[allow(clippy::too_many_arguments)]
fn person_row(
    bot: Option<&Bot>,
    size: f32,
    name: &str,
    role: &str,
    s: Standing,
    count: Option<String>,
    under: Option<AnyElement>,
    cx: &App,
) -> AnyElement {
    let muted = cx.theme().muted_foreground;
    h_flex()
        .flex_1()
        // Room before its buttons go under it, and less where the whole card has less.
        .flex_basis(px(190.))
        .min_w_0()
        .items_start()
        .gap(px(12.))
        .child(match bot {
            Some(b) => portrait(&b.avatar(), size, s.mood, 0),
            None => div().size(px(size)).flex_none().into_any_element(),
        })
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
                                .max_w(px(150.))
                                .truncate()
                                .text_size(px(text::BODY))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(name.to_string()),
                        )
                        .child(
                            div()
                                .min_w_0()
                                .truncate()
                                .text_size(to_rems(text::META))
                                .text_color(muted)
                                .child(role.to_string()),
                        ),
                )
                .child(
                    h_flex()
                        .items_start()
                        .gap(px(6.))
                        .text_size(px(text::LABEL))
                        .line_height(px(18.))
                        .text_color(s.color)
                        // Beside the first line, when the words take two.
                        .child(h_flex().flex_none().h(px(18.)).child(s.mark))
                        .child(div().min_w_0().child(match count {
                            Some(c) => format!("{} · {c}", s.words),
                            None => s.words,
                        })),
                )
                .children(under),
        )
        .into_any_element()
}
