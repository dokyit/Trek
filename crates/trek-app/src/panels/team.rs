//! The agents on one job, and how far each is (`workspace::team`): the lead on top with what the
//! job took, how much of it is done and the button that stops everyone, and its workers hanging
//! from it on a thin line. It's the Team tool in the side panel, and what the bar above the
//! composer opens into (`working_bar`).
//!
//! One row has the eye (`Team::focus`): who needs the user, with what it asks and the one button
//! here, else whoever was told something last, with those words. Under any other name there's what
//! its agent does now, or nothing but its answer once it's done. Past `FEW` workers that's all on
//! the name's line, and those that are done fold into one.
//!
//! It shows only what Trek knows: steps come from an agent's own to-do list, and an agent that
//! keeps none has none.

use crate::activity::kind_icon;
use crate::scale::{radius, space, text, to_rems};
use crate::ui::{self, KeyboardReachable as _, Tip as _};
use crate::workspace::team::{Ask, Glance, Member, Squares, Stands, Team, Took, Words};
use crate::workspace::{LineageRow, Workspace};
use crate::{fluent, palette};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{
    ActiveTheme as _, Icon, IconName, Sizable as _, StyledExt as _, h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::time::Duration;
use trek_core::team::{Kind, Over, Post, Steps};
use trek_core::types::AgentId;
use trek_i18n::t;

/// The most posts shown: what was found and asked last.
const POSTS: usize = 60;
/// The holder an agent's logo stands in, one size for all, and the logo in it.
const HOLDER: f32 = 28.;
const LOGO: f32 = 16.;
/// From the left to the line the workers hang from, which is under the middle of the lead's logo,
/// and to their holders.
const LINE: f32 = space::M + HOLDER / 2.;
const HANG: f32 = LINE + 16.;
/// How often what the job took is read again while it shows.
const READ_EVERY: Duration = Duration::from_secs(5);
/// How tall it is over the composer at most, and how wide: one line each takes more.
const OVER: f32 = 500.;
const WIDE: f32 = 524.;
const WIDER: f32 = 604.;
/// A square in the bar and between two, and in a row, which has room for larger ones.
const CELL: f32 = 7.;
const CELL_GAP: f32 = 2.;
const STEP: f32 = 8.;
const STEP_GAP: f32 = 3.;
/// A to-do list longer than this is a count.
const SQUARES: usize = 12;
/// It folds, or a row was clicked, which went to its thread.
pub struct Went;

pub struct TeamPanel {
    workspace: Entity<Workspace>,
    /// The thread whose job it shows. `None`: the one in view, in the side panel.
    thread: Option<String>,
    /// It's in a thread's own window: another's opens in the main one.
    own_window: bool,
    /// Those that are done show too, past a few.
    unfolded: bool,
    /// The clocks of those at work tick while it shows (`tick`).
    _tick: Option<Task<()>>,
    /// What the job took, and the read under way.
    took: Option<Took>,
    _read: Option<Task<()>>,
    /// How many were at work as that read began, and whether the workspace changed since.
    at_work: usize,
    moved: bool,
    _sub: Subscription,
}

impl EventEmitter<Went> for TeamPanel {}

impl TeamPanel {
    pub fn new(workspace: Entity<Workspace>, cx: &mut Context<Self>) -> Self {
        let _sub = cx.observe(&workspace, |this, _, cx| {
            this.moved = true;
            cx.notify();
        });
        Self {
            workspace,
            thread: None,
            own_window: false,
            unfolded: false,
            _tick: None,
            took: None,
            _read: None,
            at_work: 0,
            moved: false,
            _sub,
        }
    }

    /// The job `thread` is on, whatever is in view. `own_window`: over the composer of a window
    /// of that thread's own.
    pub fn of(
        workspace: Entity<Workspace>,
        thread: String,
        own_window: bool,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            thread: Some(thread),
            own_window,
            ..Self::new(workspace, cx)
        }
    }

    /// Draw again in a second, for as long as it's drawn.
    fn tick(&mut self, cx: &mut Context<Self>) {
        self._tick = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(1)).await;
            let _ = this.update(cx, |_, cx| cx.notify());
        }));
    }

    /// Read what `team` took, off the main thread: now and then, and as soon as one is done.
    fn read(&mut self, team: &Team, cx: &mut Context<Self>) {
        let same = self.took.as_ref().is_some_and(|t| t.lead == team.lead);
        let at_work = team.count(Stands::live);
        if same && self._read.is_some() && at_work == self.at_work {
            return;
        }
        (self.at_work, self.moved) = (at_work, false);
        let Some(ask) = Ask::of(self.workspace.read(cx), team) else {
            self.took = None;
            return;
        };
        if !same {
            self.took = Some(Took {
                lead: team.lead.clone(),
                ..Default::default()
            });
        }
        let lead = team.lead.clone();
        (self.workspace).update(cx, |ws, cx| ws.board_wanted(&lead, cx));
        let store = self.workspace.read(cx).store.clone();
        let was = self.took.clone();
        self._read = Some(cx.spawn(async move |this, cx| {
            let took = cx
                .background_executor()
                .spawn(async move { ask.read(&store, was) })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.took = Some(took);
                cx.notify();
            });
            cx.background_executor().timer(READ_EVERY).await;
            let _ = this.update(cx, |this, cx| {
                this._read = None;
                // What an agent used comes after its turn's end.
                if this.moved {
                    cx.notify();
                }
            });
        }));
    }

    fn open(&self, m: &Member, cx: &mut Context<Self>) {
        (self.workspace).update(cx, |ws, cx| {
            // What's in this window already stays in it.
            if !self.own_window || self.thread.as_ref() != Some(&m.id) {
                LineageRow::go(ws, &m.id, self.own_window, cx);
            }
            if let Some(row) = &m.row {
                ws.reveal_sub_agent(&m.id, row, cx);
            }
        });
        cx.emit(Went);
    }

    /// A worker: who, what it does now and how far it is. `ix` is its place among the members.
    fn row(&self, team: &Team, ix: usize, place: Place, cx: &mut Context<Self>) -> AnyElement {
        let m = &team.members[ix];
        let theme = cx.theme().clone();
        let Place {
            here,
            last,
            few,
            focus,
            far: room,
        } = place;
        let muted = ui::muted_in(here, cx);
        let asks = (m.stands == Stands::NeedsYou)
            .then(|| self.workspace.read(cx).asks(&m.id))
            .flatten();
        let warns = shared(team, ix).filter(|_| m.stands == Stands::Working);
        let now = match m.stands {
            // In the eye, what it asks has a place of its own.
            Stands::NeedsYou if focus => Some(t!("team-needs-you")),
            Stands::NeedsYou => asks.clone().or_else(|| Some(t!("team-needs-you"))),
            Stands::Working => warns.clone().or_else(|| m.doing.clone()),
            Stands::Paused => Some(t!("team-paused")),
            Stands::Failed => Some(t!("team-failed")),
            Stands::Stopped => Some(t!("team-stopped")),
            Stands::Finished => m.answer.clone().or_else(|| Some(t!("team-finished"))),
        };
        // How long it has been at it, or was.
        let was = || {
            let took = self.took.as_ref()?.turns.get(&m.id)?;
            let ms: i64 = took.iter().map(|(from, to)| to - from).sum();
            Some(Duration::from_millis(ms.max(0) as u64))
        };
        let elapsed = m.elapsed.or_else(was).map(trek_time::elapsed);
        // It may be cut short in its row.
        let tip = (now.iter().chain(&elapsed).cloned())
            .collect::<Vec<_>>()
            .join(" · ");
        let color = match m.stands {
            Stands::NeedsYou => palette::needs_you_text(cx),
            Stands::Failed => palette::failed(cx),
            _ if warns.is_some() => theme.foreground.opacity(0.88),
            _ => muted,
        };
        let icon = match m.stands {
            Stands::NeedsYou => Some(mark(m.stands, CELL, cx).into_any_element()),
            Stands::Working if warns.is_some() => Some(small(IconName::TriangleAlert)),
            Stands::Working => (m.kind.filter(|_| m.doing.is_some()))
                .map(|k| kind_icon(k).size(px(12.)).into_any_element()),
            Stands::Finished => Some(small(IconName::Check)),
            _ => None,
        };
        // Under the name of one at work, among a few; else beside it, as little of it as fits.
        let under = focus || (few && m.stands.live());
        let now = now.map(|now| {
            h_flex()
                .id(match warns {
                    Some(_) => ("team-shared", ix),
                    None => ("team-now", ix),
                })
                .test_support()
                .min_w_0()
                .gap(px(space::S))
                .line_height(px(18.))
                .text_size(to_rems(text::LABEL))
                .text_color(color)
                .children(icon.map(|i| h_flex().flex_none().w(px(12.)).justify_center().child(i)))
                .child(div().min_w_0().truncate().child(now))
        });
        let name = div()
            .min_w_0()
            .truncate()
            .line_height(px(20.))
            .text_size(to_rems(text::BODY))
            .map(|el| match m.stands.live() {
                true => el.font_medium(),
                // Over and done with.
                false => el.text_color(muted),
            })
            .child(m.title.clone());
        // One that's done says so, whatever its list was: it took so long, as one that keeps no list
        // is at it for so long.
        let far = match m.steps.filter(|_| m.stands != Stands::Finished) {
            Some(s) => Some(squares(s, m.stands, (STEP, STEP_GAP), cx)),
            None => elapsed.map(|e| {
                div()
                    .id(("team-ran", ix))
                    .test_support()
                    .flex_none()
                    .line_height(px(20.))
                    .text_size(to_rems(text::LABEL))
                    .text_color(muted)
                    .child(e)
                    .into_any_element()
            }),
        };
        // As wide in every row, so what's beside them ends at one edge.
        let far = match room > 0. {
            true => Some(
                h_flex()
                    .flex_none()
                    .min_w(px(room))
                    .justify_end()
                    .children(far)
                    .into_any_element(),
            ),
            false => far,
        };
        let line = h_flex().w_full().min_w_0().gap(px(space::M));
        let (line, now) = match under {
            true => (line.child(name.flex_1()), now),
            false => (
                line.child(match few {
                    true => name.flex_none().max_w(relative(0.5)),
                    // Below each other, so they can be read down.
                    false => name.flex_none().w(relative(0.4)),
                })
                .child(div().flex_1().min_w_0().children(now)),
                None,
            ),
        };
        let block = focus.then(|| self.block(team, ix, asks, cx)).flatten();
        let pad = match (few, focus) {
            (true, _) | (_, true) => space::M,
            _ => space::HAIR,
        };
        // The row in the eye is a card among them.
        let corner = match focus {
            true => fluent::surface(radius::CARD),
            false => fluent::control(radius::CONTROL),
        };
        // One at work that does nothing yet has its name alone.
        let (top, words) = beside(now.is_some());
        let to = m.clone();
        div()
            .relative()
            .pl(px(HANG - space::S))
            .when(few || focus, |el| el.pb(px(space::XS)))
            .child(hang(pad + top + HOLDER / 2., last, cx))
            .child(
                h_flex()
                    .id(("team-row", ix))
                    .role(Role::Button)
                    .aria_label(m.title.clone())
                    .keyboard_reachable(cx)
                    .test_support()
                    .items_start()
                    .gap(px(space::M))
                    .px(px(space::S))
                    .pr(px(space::M))
                    .py(px(pad))
                    .rounded(px(corner))
                    .cursor_pointer()
                    .when(focus, |el| el.bg(theme.muted_foreground.opacity(0.06)))
                    .when(here, |el| el.bg(ui::chosen_place(cx)))
                    .when(!here, |el| {
                        el.hover(|s| s.bg(theme.foreground.opacity(0.06)))
                            .active(|s| s.bg(theme.foreground.opacity(0.09)))
                    })
                    .when(!under && !tip.is_empty(), |el| el.tip(tip))
                    .child(logo(&m.agent, top, cx).when(!m.stands.live(), |el| el.opacity(0.6)))
                    .child(
                        v_flex()
                            .pt(px(words))
                            .flex_1()
                            .min_w_0()
                            .child(line.children(far))
                            .children(now)
                            .children(block),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| this.open(&to, cx))),
            )
            .into_any_element()
    }

    /// What the row in the eye has to say, on a tint of its own: what its agent asks the user and
    /// where to answer, or what another on the job told it, or it another.
    fn block(
        &self,
        team: &Team,
        ix: usize,
        asks: Option<String>,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let m = &team.members[ix];
        let theme = cx.theme().clone();
        let block = |id: &'static str| {
            h_flex()
                .id((id, ix))
                .test_support()
                .w_full()
                .mt(px(space::S))
                .px(px(space::M))
                .py(px(space::S))
                .gap(px(space::L))
                .rounded(px(fluent::control(radius::CONTROL)))
                .bg(match m.stands {
                    Stands::NeedsYou => palette::needs_you(cx).opacity(0.1),
                    Stands::Working => palette::working(cx).opacity(0.1),
                    _ => theme.muted_foreground.opacity(0.1),
                })
                .line_height(px(18.))
        };
        if m.stands == Stands::NeedsYou {
            let to = m.clone();
            let answer = Button::new(("team-answer", ix))
                .small()
                .label(t!("team-answer"))
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.open(&to, cx);
                }));
            return Some(
                block("team-asks")
                    .text_size(to_rems(text::BODY))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .line_clamp(4)
                            .text_ellipsis()
                            .child(asks?),
                    )
                    .child(div().flex_none().child(ui::ember_button(answer, cx)))
                    .into_any_element(),
            );
        }
        let words = m.said.as_ref()?;
        let who = speaker(words, m, team)?;
        let name = HighlightStyle {
            color: Some(theme.foreground),
            font_weight: Some(FontWeight::MEDIUM),
            ..Default::default()
        };
        // Nobody will answer, unless that one is given more to do: that's the news, and stands out
        // instead.
        let over = words.over.zip(asked(words, team));
        let said = StyledText::new(format!("{who}  {}", words.text))
            .with_highlights(over.is_none().then_some((0..who.len(), name)));
        let over = over.map(|(over, who)| {
            div()
                .id(("team-unanswered", ix))
                .test_support()
                .truncate()
                .text_color(theme.foreground)
                .font_medium()
                .child(match over {
                    Over::Finished => t!("team-over-finished", who = who),
                    Over::Stopped => t!("team-over-stopped", who = who),
                    Over::Failed => t!("team-over-failed", who = who),
                })
        });
        Some(
            block("team-said")
                .text_size(to_rems(text::LABEL))
                .text_color(theme.foreground.opacity(0.72))
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .children(over)
                        .child(div().line_clamp(3).text_ellipsis().child(said)),
                )
                .into_any_element(),
        )
    }

    /// The lead: what the job is, how long it has gone on and what it took, and how much of it is
    /// done. Over the composer (`folds`) it folds back into the bar there.
    fn lead(
        &self,
        team: &Team,
        glance: Option<&Glance>,
        folds: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let m = &team.members[0];
        let muted = cx.theme().muted_foreground;
        let took = self.took.as_ref().filter(|t| t.lead == team.lead);
        let time = (team.since.zip(Took::until(took, team)))
            .map(|(from, to)| Duration::from_millis((to - from).max(0) as u64))
            .map(trek_time::elapsed);
        let under: Vec<String> = time.into_iter().chain(took.and_then(Took::cost)).collect();
        let (top, words) = beside(!under.is_empty());
        let to = m.clone();
        let theme = cx.theme().clone();
        h_flex()
            .items_start()
            .gap(px(space::M))
            .child(
                h_flex()
                    .id(("team-row", 0usize))
                    .role(Role::Button)
                    .aria_label(m.title.clone())
                    .keyboard_reachable(cx)
                    .test_support()
                    .flex_1()
                    .min_w_0()
                    .items_start()
                    .gap(px(space::M))
                    .px(px(space::M))
                    .py(px(space::S))
                    .rounded(px(fluent::control(radius::CONTROL)))
                    .cursor_pointer()
                    .hover(|s| s.bg(theme.foreground.opacity(0.05)))
                    .active(|s| s.bg(theme.foreground.opacity(0.09)))
                    .child(logo(&m.agent, top, cx))
                    .child(
                        v_flex()
                            .pt(px(words))
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .truncate()
                                    .line_height(px(20.))
                                    .text_size(to_rems(text::TITLE))
                                    .font_semibold()
                                    .child(m.title.clone()),
                            )
                            .when(!under.is_empty(), |el| {
                                el.child(
                                    div()
                                        .id("team-took")
                                        .test_support()
                                        .truncate()
                                        .line_height(px(18.))
                                        .text_size(to_rems(text::LABEL))
                                        .text_color(muted)
                                        .child(under.join(" · ")),
                                )
                            }),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| this.open(&to, cx))),
            )
            .child(
                h_flex()
                    .flex_none()
                    .pt(px(space::XS))
                    .gap(px(space::XS))
                    .children(glance.map(|g| count(g, cx)))
                    .when(team.count(Stands::live) > 0, |el| {
                        let lead = team.lead.clone();
                        el.child(
                            Button::new("team-stop")
                                .small()
                                .ghost()
                                .child(
                                    // As on the composer's Stop.
                                    h_flex()
                                        .gap(px(space::S))
                                        .text_color(muted)
                                        .child(square(8., muted))
                                        .child(t!("team-stop")),
                                )
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.workspace.update(cx, |ws, cx| ws.stop_team(&lead, cx))
                                })),
                        )
                    })
                    .when(folds, |el| {
                        el.child(
                            Button::new("team-fold")
                                .small()
                                .ghost()
                                .icon(IconName::ChevronDown)
                                .tooltip(t!("sidebar-show-less"))
                                .on_click(cx.listener(|_, _, _, cx| cx.emit(Went))),
                        )
                    }),
            )
            .into_any_element()
    }

    /// What one told the others.
    fn post(p: &Post, team: &Team, cx: &App) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        let who = |id: &str| team.members.iter().find(|m| m.id == id);
        let says = match (&p.to, p.kind) {
            (Some(to), Kind::Needs) => who(to).map(|m| t!("team-asks-one", who = m.title.clone())),
            (Some(to), _) => who(to).map(|m| t!("team-tells-one", who = m.title.clone())),
            (None, Kind::Needs) => Some(t!("team-asks")),
            (None, _) => None,
        };
        h_flex()
            .items_start()
            .gap(px(space::M))
            .px(px(space::M))
            .py(px(space::S))
            .child(
                h_flex()
                    .flex_none()
                    .w(px(HOLDER))
                    .children(who(&p.from).map(|m| logo(&m.agent, beside(true).0, cx))),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(space::HAIR))
                    .child(
                        h_flex()
                            .gap(px(space::S))
                            .line_height(px(18.))
                            .text_size(to_rems(text::LABEL))
                            .text_color(muted)
                            .child(div().min_w_0().truncate().child(match who(&p.from) {
                                Some(m) => m.title.clone(),
                                None => p.name.clone(),
                            }))
                            .children(says.map(|s| {
                                div().flex_none().max_w(relative(0.5)).truncate().child(s)
                            }))
                            .child(div().flex_1())
                            .child(div().flex_none().child(trek_time::relative(p.at))),
                    )
                    .child(
                        div()
                            .line_height(px(19.))
                            .text_size(to_rems(text::BODY))
                            .child(p.text.clone()),
                    )
                    .when(!p.files.is_empty(), |el| {
                        el.child(
                            div()
                                .line_height(px(18.))
                                .truncate()
                                .text_size(to_rems(text::LABEL))
                                .text_color(muted)
                                .child(p.files.join(", ")),
                        )
                    }),
            )
            .into_any_element()
    }
}

/// Where a worker's row is: for the thread in view, the last on the line, one of a few, the one in
/// the eye, and how much room its steps have at the end of the line.
#[derive(Clone, Copy)]
struct Place {
    here: bool,
    last: bool,
    few: bool,
    focus: bool,
    far: f32,
}

fn small(icon: IconName) -> AnyElement {
    Icon::new(icon).size(px(12.)).into_any_element()
}

/// The files the worker at `ix` changes along with another, in words: the one thing here that may
/// need a look. Once, not under both.
fn shared(team: &Team, ix: usize) -> Option<String> {
    let m = &team.members[ix];
    let told = (m.with.iter()).all(|title| {
        (team.members[..ix].iter()).any(|o| o.title == *title && o.with.contains(&m.title))
    });
    (!m.shared.is_empty() && !told).then(|| {
        let names = |f: &String| f.rsplit(['/', '\\']).next().unwrap_or(f).to_string();
        let files: Vec<String> = m.shared.iter().map(names).collect();
        t!(
            "team-shared",
            files = files.join(", "),
            who = m.with.join(", ")
        )
    })
}

/// What `id` goes by here: the lead by its agent, another by its job. `None`: it's no longer on it.
fn called(id: &str, team: &Team) -> Option<String> {
    (team.members.iter().find(|m| m.id == id)).map(|m| match m.lead {
        true => m.agent.display_name(),
        false => m.title.clone(),
    })
}

/// Who `w` is for, if it's for one.
fn asked(w: &Words, team: &Team) -> Option<String> {
    called(w.to.as_deref()?, team)
}

/// Who said `w`, under `m`'s name: another by what it's `called`, and `m` itself by who it speaks to.
/// `None`: one who is no longer on the job.
fn speaker(w: &Words, m: &Member, team: &Team) -> Option<String> {
    if w.from != m.id {
        return called(&w.from, team);
    }
    Some(match (asked(w, team), w.asks) {
        (Some(who), true) => t!("team-asks-one", who = who),
        (Some(who), false) => t!("team-tells-one", who = who),
        (None, _) => t!("team-asks"),
    })
}

/// How far down a row its holder starts, and its words: the holder is shorter than `two` lines and
/// taller than one, and each stands at the middle of the other.
fn beside(two: bool) -> (f32, f32) {
    match two {
        true => ((38. - HOLDER) / 2., 0.),
        false => (0., (HOLDER - 20.) / 2.),
    }
}

/// An agent's logo in its holder, which is the same for every agent, `top` down its row.
fn logo(agent: &AgentId, top: f32, cx: &App) -> Div {
    // These two leave a quarter of their own box empty.
    let size = match ui::logo_key(agent) {
        Some("opencode" | "groq") => LOGO * 1.25,
        _ => LOGO,
    };
    let ink = cx.theme().foreground;
    h_flex()
        .flex_none()
        .mt(px(top))
        .size(px(HOLDER))
        .justify_center()
        .rounded(px(radius::FULL))
        .border_1()
        .border_color(ink.opacity(0.12))
        .bg(ink.opacity(0.03))
        .child(ui::agent_mark(agent, px(size), cx))
}

/// The line a worker hangs from, and its bend at the middle of its logo, `y` down its row.
fn hang(y: f32, last: bool, cx: &App) -> Div {
    let color = cx.theme().foreground.opacity(0.15);
    div()
        .absolute()
        .left(px(LINE))
        .top_0()
        .bottom_0()
        .w(px(HANG - LINE - space::XS))
        .child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .w_full()
                .h(px(y))
                .border_l_1()
                .border_b_1()
                .rounded_bl(px(radius::CONTROL))
                .border_color(color),
        )
        .when(!last, |el| {
            el.child(
                div()
                    .absolute()
                    .top(px(y - radius::CONTROL))
                    .bottom_0()
                    .left_0()
                    .w(px(1.))
                    .bg(color),
            )
        })
}

fn square(size: f32, color: Hsla) -> Div {
    div()
        .flex_none()
        .size(px(size))
        // scale: ok, a few pixels wide
        .rounded(px(size / 4.))
        .bg(color)
}

/// How an agent stands, as a square: the same wherever one is drawn.
fn mark(stands: Stands, size: f32, cx: &App) -> Div {
    let ink = cx.theme().foreground;
    match stands {
        Stands::Finished => square(size, ink.opacity(0.6)),
        Stands::NeedsYou => square(size, palette::needs_you(cx)),
        Stands::Working => square(size, palette::working(cx)),
        // Red is a ring.
        Stands::Failed => square(size, transparent_black())
            .border_1()
            .border_color(palette::failed(cx)),
        Stands::Paused | Stands::Stopped => square(size, ink.opacity(0.13)),
    }
}

/// The to-do list of an agent that `stands` so, a square a step: done, under way and to come.
fn squares(s: Steps, stands: Stands, (size, gap): (f32, f32), cx: &App) -> AnyElement {
    let label = t!("team-steps", done = s.done, all = s.all);
    if s.all > SQUARES {
        return div()
            .text_size(to_rems(text::LABEL))
            .text_color(cx.theme().muted_foreground)
            .child(label)
            .into_any_element();
    }
    h_flex()
        .id("team-steps")
        .role(Role::Image)
        .aria_label(label)
        .flex_none()
        .gap(px(gap))
        .children((0..s.all).map(|i| match i {
            i if i < s.done => mark(Stands::Finished, size, cx),
            i if i < s.done + s.under_way => mark(stands, size, cx),
            _ => square(size, cx.theme().foreground.opacity(0.13)),
        }))
        .into_any_element()
}

/// How much of a job is done: "4 of 11 steps", "3 of 12 done".
pub fn done(g: &Glance) -> String {
    match g.steps {
        true => t!("team-steps", done = g.done, all = g.all),
        false => t!("team-done", done = g.done, all = g.all),
    }
}

/// How much of a job is done, its number in the ink.
fn count(g: &Glance, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let said = done(g);
    let n = g.done.to_string();
    let at = said.find(&n).unwrap_or(0);
    let number = HighlightStyle {
        color: Some(theme.foreground),
        font_weight: Some(FontWeight::MEDIUM),
        ..Default::default()
    };
    div()
        .id("team-count")
        .test_support()
        .flex_none()
        .px(px(space::XS))
        .text_size(px(text::LABEL))
        .text_color(theme.muted_foreground)
        .child(StyledText::new(said).with_highlights([(at..at + n.len(), number)]))
        .into_any_element()
}

/// A job at a glance: who is at it, a square for each step or agent, and how much is done.
pub fn glance(g: &Glance, cx: &App) -> AnyElement {
    let squares = match &g.squares {
        Squares::Steps(of) => {
            h_flex()
                .gap(px(space::S))
                .children(of.iter().filter_map(|(stands, s)| match s {
                    Some(s) => Some(squares(*s, *stands, (CELL, CELL_GAP), cx)),
                    // It has no steps, and needs the user all the same.
                    None if *stands == Stands::NeedsYou => {
                        Some(mark(*stands, CELL, cx).into_any_element())
                    }
                    None => None,
                }))
        }
        // Up to twenty in a row, and then in two or three.
        Squares::Agents(all) => v_flex().gap(px(CELL_GAP)).children(
            (all.chunks(all.len().div_ceil(all.len().div_ceil(20).max(1)).max(1))).map(|row| {
                h_flex()
                    .gap(px(CELL_GAP))
                    .children(row.iter().map(|s| mark(*s, CELL, cx)))
            }),
        ),
    };
    let drawn = match &g.squares {
        Squares::Steps(of) => {
            (of.iter()).any(|(stands, s)| s.is_some() || *stands == Stands::NeedsYou)
        }
        Squares::Agents(all) => !all.is_empty(),
    };
    h_flex()
        .flex_none()
        .gap(px(space::M))
        .child(ui::logos(&g.logos, 14., transparent_black(), cx))
        .when(drawn, |el| el.child(squares))
        .child(count(g, cx))
        .into_any_element()
}

impl Render for TeamPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        #[cfg(any(test, feature = "test-support", feature = "shots"))]
        crate::test_support::rendered("TeamPanel");
        let ws = self.workspace.read(cx);
        let here = ws.current_thread().map(|t| t.id.clone());
        let of = self.thread.clone().or_else(|| here.clone());
        let Some(team) = of.as_deref().and_then(|id| ws.team_of(id)) else {
            self._tick = None;
            return super::empty(t!("team-none"), cx).into_any_element();
        };
        let glance = ws.team_glance(&team.lead);
        self.read(&team, cx);
        if team.count(Stands::live) > 0 {
            self.tick(cx);
        }
        // Over the lead's composer, or beside it, where the user is goes without saying.
        let beside = self.thread.is_none();
        let is_here = |m: &Member| {
            beside && !m.lead && m.row.is_none() && here.as_deref() == Some(m.id.as_str())
        };
        let few = team.few();
        let fold = !few && !self.unfolded;
        let shown: Vec<(usize, &Member)> = (team.members.iter().enumerate().skip(1))
            .filter(|(_, m)| !(fold && m.stands == Stands::Finished))
            .collect();
        let folded = team.members.len() - 1 - shown.len();
        let focus = team.focus();
        let far = (shown.iter().filter(|_| !few))
            .filter_map(|(_, m)| m.steps.filter(|s| s.all <= SQUARES))
            .map(|s| s.all as f32 * (STEP + STEP_GAP) - STEP_GAP)
            .fold(0., f32::max);
        let lead = self.lead(&team, glance.as_ref(), !beside, cx);
        let mut list = v_flex();
        for (n, (ix, m)) in shown.iter().enumerate() {
            let place = Place {
                here: is_here(m),
                last: folded == 0 && n + 1 == shown.len(),
                few,
                focus: focus == Some(*ix),
                far,
            };
            list = list.child(self.row(&team, *ix, place, cx));
        }
        if folded > 0 {
            let muted = cx.theme().muted_foreground;
            list = list.child(
                div()
                    .relative()
                    .pl(px(HANG - space::S))
                    .child(hang(space::XS + 10., true, cx))
                    .child(
                        h_flex()
                            .id("team-folded")
                            .role(Role::Button)
                            .keyboard_reachable(cx)
                            .test_support()
                            .gap(px(space::M))
                            .px(px(space::S))
                            .py(px(space::XS))
                            .rounded(px(fluent::control(radius::CONTROL)))
                            .cursor_pointer()
                            .hover(|s| s.bg(cx.theme().foreground.opacity(0.05)))
                            .text_color(muted)
                            .child(
                                h_flex()
                                    .w(px(HOLDER))
                                    .h(px(20.))
                                    .justify_center()
                                    .child(Icon::new(IconName::Check).size(px(12.))),
                            )
                            .child(
                                div()
                                    .text_size(to_rems(text::BODY))
                                    .child(t!("team-folded", count = folded)),
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.unfolded = true;
                                cx.notify();
                            })),
                    ),
            );
        }
        if !beside {
            // However many there are, who leads and the button stay in view.
            return v_flex()
                .id("team-view")
                .test_support()
                .w(px(if few { WIDE } else { WIDER }))
                .max_h(px(OVER))
                .gap(px(space::XS))
                .child(div().flex_none().child(lead))
                .child(
                    div()
                        .id("team-rows")
                        .flex_initial()
                        .min_h_0()
                        .overflow_y_scroll()
                        .child(list),
                )
                .into_any_element();
        }
        let list = v_flex().gap(px(space::XS)).child(lead).child(list);
        // What each does and changes is in its row.
        let posts: Vec<AnyElement> = (team.posts.iter().rev())
            .filter(|p| matches!(p.kind, Kind::Found | Kind::Needs))
            .take(POSTS)
            .map(|p| Self::post(p, &team, cx))
            .collect();
        let list = list.when(!posts.is_empty(), |el| {
            el.child(div().mt(px(space::XL)).h(px(1.)).bg(cx.theme().border))
                .child(
                    div()
                        .id("team-board")
                        .test_support()
                        .mt(px(space::L))
                        .mb(px(space::XS))
                        .px(px(space::M))
                        .text_size(to_rems(text::LABEL))
                        .font_medium()
                        .text_color(cx.theme().muted_foreground)
                        .child(t!("team-board")),
                )
                .children(posts)
        });
        div()
            .id("team-panel")
            .test_support()
            .size_full()
            .overflow_y_scroll()
            .px(px(space::M))
            .py(px(space::M))
            .child(list.w_full().max_w(px(720.)).mx_auto())
            .into_any_element()
    }
}
