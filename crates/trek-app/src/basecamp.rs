//! Basecamp: what's running and what needs the user, then the range's work in numbers: totals,
//! agent time, tokens, cost or turns over time by agent, tables by agent, model and project, the
//! longest and costliest threads, how the work went (outcomes, tool calls, lines, pull requests),
//! how the user and the agents worked together (waits, approvals, when, streaks), and each plan's
//! limits. A click on any figure lists the threads behind it in a drawer.
//!
//! The numbers are worked out off the main thread, every range in one pass (`summaries`, from
//! `trek_core::basecamp`'s cache, which reads only the threads that moved on since the last
//! pass), when Basecamp opens, soon after launch, and whenever threads change while it's open;
//! switching range only draws another range's. Frames only draw them. The phone's
//! Basecamp reads the same `Summary` (`summary`); older phones, the recap through the helpers at
//! the end of this file.

use crate::palette;
use crate::scale::{radius, text};
use crate::ui;
use crate::ui::Tip as _;
use crate::workspace::{Route, Workspace, fmt_tokens};
use chrono::{DateTime, Datelike as _, Duration as Days, NaiveDate, TimeZone};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, IconName, Sizable as _, StyledExt as _, h_flex,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;
use trek_core::basecamp::insights::{self, Insights, Pick, Picked, Streaks};
use trek_core::basecamp::{self, Range, Recap, ThreadActivity};
use trek_core::pricing::Spend;
use trek_core::store::ToolKind;
use trek_core::store::{Activity, Thread, UsageRow, now_ms};
use trek_core::{AgentId, RunState, TokenUsage, UsageCost};
use trek_i18n::{Said, said, t};

actions!(basecamp, [Leave]);

/// Rows of "Needs review" shown before "Show more".
const REVIEW_ROWS: usize = 8;
/// The activity chart's bars, at their tallest.
const CHART_HEIGHT: f32 = 96.;
/// A bar's widest: a week's seven stay bars, not blocks.
const MAX_BAR: f32 = 28.;
/// The tables' number columns.
const NUMBER_WIDTH: f32 = 84.;
/// How far the numbers give way, and how much room the name keeps, when the page is narrow.
const NUMBER_MIN_WIDTH: f32 = 44.;
const NAME_MIN_WIDTH: f32 = 96.;

/// What the summaries were worked out from: another key means they're out of date.
#[derive(Debug, Clone, PartialEq)]
struct Key {
    /// Today's start: a new day moves every range (and a new week the week).
    day: i64,
    turns: u64,
    threads_gen: u64,
    threads: usize,
    latest: i64,
    /// The custom range shown, worked out with the presets.
    custom: Option<Range>,
}

/// How long after the window opens Basecamp reads its numbers on its own, so they're there
/// when it's first opened.
const WARM_UP: Duration = Duration::from_secs(10);

/// A figure clicked: what it asks for, what it's called, the range it was read in, and the
/// threads behind it once they're found.
#[derive(Debug, Clone, PartialEq)]
pub struct Picking {
    pub pick: Pick,
    pub title: Said,
    pub range: Range,
    pub found: Option<Vec<Picked>>,
}

pub struct Basecamp {
    workspace: Entity<Workspace>,
    focus: FocusHandle,
    range: Range,
    /// The days "Custom" stands for, kept while another range is shown.
    custom: Range,
    /// Each range's numbers as last worked out, by `Range::index`: switching range shows
    /// them at once, and reopening shows them while they're brought up to date.
    summaries: [Option<Arc<Summary>>; 5],
    key: Option<Key>,
    computing: bool,
    /// Why the last pass couldn't read the history, if it couldn't: drawn instead of an empty
    /// page, which would read as a fresh install.
    load_error: Option<String>,
    /// Passes over the store run so far (switching range runs none).
    pub passes: usize,
    /// On screen (the main window's route).
    open: bool,
    /// The chart's bar under the pointer.
    hovered: Option<usize>,
    /// What the trend chart measures.
    metric: Metric,
    /// "Needs review" lists every thread, not just the first `REVIEW_ROWS`.
    review_expanded: bool,
    /// The threads behind a clicked figure, in the drawer.
    picking: Option<Picking>,
    _pick: Option<Task<()>>,
    _compute: Option<Task<()>>,
    /// While open: a tick a minute (relative times move on, the day may turn over).
    _clock: Option<Task<()>>,
    _warm_up: Option<Task<()>>,
    _subscription: Subscription,
}

/// What a click on a tile does.
#[derive(Clone)]
enum Click {
    /// Lists the threads behind it in the range shown.
    Pick(Pick, Said),
    /// … in another range.
    PickIn(Pick, Said, Range),
    /// Opens a thread.
    Open(String),
}

/// The drawer of threads behind a figure.
const DRAWER_WIDTH: f32 = 400.;
/// The heatmap's cells.
const HEAT_CELL: f32 = 14.;

impl Basecamp {
    pub fn new(workspace: Entity<Workspace>, cx: &mut Context<Self>) -> Self {
        let _subscription = cx.observe(&workspace, |this, _, cx| this.sync(cx));
        // Read once in the background soon after launch, so the first open has its numbers.
        let _warm_up = (!cfg!(any(test, feature = "test-support"))).then(|| {
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(WARM_UP).await;
                let _ = this.update(cx, |this, cx| this.refresh(cx));
            })
        });
        let today = chrono::Local::now().date_naive();
        let mut this = Self {
            workspace,
            focus: cx.focus_handle(),
            range: Range::Today,
            custom: Range::custom(today - Days::days(13), today),
            summaries: Default::default(),
            key: None,
            computing: false,
            load_error: None,
            passes: 0,
            open: false,
            hovered: None,
            metric: Metric::default(),
            review_expanded: false,
            picking: None,
            _pick: None,
            _compute: None,
            _clock: None,
            _warm_up,
            _subscription,
        };
        this.sync(cx);
        this
    }

    pub fn focus_handle(&self) -> FocusHandle {
        self.focus.clone()
    }

    /// The range's numbers on screen, as last worked out (perhaps while newer ones are). A custom
    /// range's only while they're of the days picked.
    fn shown(&self) -> Option<&Arc<Summary>> {
        self.summaries[self.range.index()]
            .as_ref()
            .filter(|s| s.recap.window.range == self.range)
    }

    /// Everything on screen, once it's up to date.
    #[cfg(any(test, feature = "test-support"))]
    pub fn summary(&self) -> Option<&Summary> {
        self.shown().map(|s| &**s).filter(|_| !self.computing)
    }

    /// Everything on screen now, up to date or not.
    #[cfg(any(test, feature = "test-support"))]
    pub fn shown_summary(&self) -> Option<&Summary> {
        self.shown().map(|s| &**s)
    }

    /// The chart's bar under the pointer.
    #[cfg(any(test, feature = "test-support"))]
    pub fn hovered_bar(&self) -> Option<usize> {
        self.hovered
    }

    /// The drawer's figure and its threads, while it's open.
    pub fn picking(&self) -> Option<&Picking> {
        self.picking.as_ref()
    }

    pub fn range(&self) -> Range {
        self.range
    }

    pub fn metric(&self) -> Metric {
        self.metric
    }

    /// Follow the workspace: open or close with the route, and bring the numbers up to date
    /// when threads moved.
    fn sync(&mut self, cx: &mut Context<Self>) {
        let open = self.workspace.read(cx).route == Route::Basecamp;
        if open != self.open {
            self.open = open;
            self.hovered = None;
            // The drawer is for the page as it was: leaving closes it.
            if !open {
                self.picking = None;
                self._pick = None;
            }
            self._clock = open.then(|| {
                cx.spawn(async move |this, cx| {
                    loop {
                        cx.background_executor()
                            .timer(Duration::from_secs(60))
                            .await;
                        if this.update(cx, |this, cx| this.tick(now_ms(), cx)).is_err() {
                            break;
                        }
                    }
                })
            });
            cx.notify();
        }
        if open {
            self.refresh(cx);
            // The needs lists read the workspace as it is now.
            cx.notify();
        }
    }

    /// Show `range`: what was worked out for it is drawn at once (every preset is worked out in
    /// the same pass), nothing is read again. A custom range is worked out when it's picked.
    pub fn set_range(&mut self, range: Range, cx: &mut Context<Self>) {
        if let Range::Custom { .. } = range {
            self.custom = range;
        }
        if range != self.range {
            self.range = range;
            self.hovered = None;
            self.refresh(cx);
            cx.notify();
        }
    }

    /// Move one end of the custom range by `days` (`end` false: its first day). The last day
    /// stays on or before today, the first on or before the last.
    pub fn shift_custom(&mut self, end: bool, days: i64, cx: &mut Context<Self>) {
        let today = chrono::Local::now().date_naive();
        let Some((mut a, mut b)) = self.custom.days() else {
            return;
        };
        if end {
            b = (b + Days::days(days)).min(today).max(a);
        } else {
            a = (a + Days::days(days)).min(b);
        }
        self.set_range(Range::custom(a, b), cx);
    }

    pub fn set_metric(&mut self, metric: Metric, cx: &mut Context<Self>) {
        if metric != self.metric {
            self.metric = metric;
            cx.notify();
        }
    }

    /// Open the drawer on the threads behind `pick` in the range shown: found off the main
    /// thread from what's gathered (only what changed since is read).
    pub fn show_threads(&mut self, pick: Pick, title: impl Into<Said>, cx: &mut Context<Self>) {
        self.show_threads_in(pick, title.into(), self.range, cx);
    }

    fn show_threads_in(&mut self, pick: Pick, title: Said, range: Range, cx: &mut Context<Self>) {
        self.picking = Some(Picking {
            pick: pick.clone(),
            title,
            range,
            found: None,
        });
        cx.notify();
        let ws = self.workspace.read(cx);
        let (store, cache) = (ws.store.clone(), ws.basecamp_cache.clone());
        let task = cx.background_executor().spawn({
            let pick = pick.clone();
            async move {
                let now = chrono::Local::now();
                cache
                    .with(&store, |g| {
                        let window = g.window(range, &now);
                        let mut picked =
                            insights::pick(&window, &now.timezone(), g.threads_in(&window), &pick);
                        // The failures list says why each thread's turns failed.
                        if pick == Pick::Failed {
                            match store.failed_turns(window.start, window.end) {
                                Ok(failed) => insights::with_reasons(&mut picked, &failed),
                                Err(e) => tracing::warn!("basecamp failed turns: {e:#}"),
                            }
                        }
                        picked
                    })
                    .unwrap_or_else(|e| {
                        tracing::warn!("basecamp: {e:#}");
                        vec![]
                    })
            }
        });
        self._pick = Some(cx.spawn(async move |this, cx| {
            let found = task.await;
            let _ = this.update(cx, |this, cx| {
                if let Some(p) = this
                    .picking
                    .as_mut()
                    .filter(|p| p.pick == pick && p.range == range)
                {
                    p.found = Some(found);
                    cx.notify();
                }
            });
        }));
    }

    pub fn close_threads(&mut self, cx: &mut Context<Self>) {
        if self.picking.take().is_some() {
            self._pick = None;
            cx.notify();
        }
    }

    /// The clock moved on to `now`: summaries still current only move their "now", ones that
    /// aren't (a new day) are worked out again. Either way they're drawn again, relative times
    /// with them.
    pub fn tick(&mut self, now: i64, cx: &mut Context<Self>) {
        self.refresh(cx);
        if !self.computing {
            for summary in self.summaries.iter_mut().flatten() {
                Arc::make_mut(summary).recap.now = now;
            }
        }
        cx.notify();
    }

    /// Bring every range's numbers up to date if what they were worked out from changed. One
    /// pass at a time, off the main thread: it reads only the threads that moved on since the
    /// last (`basecamp::Cache`), then works out every preset (and the custom range, while it's
    /// shown). The very first, with nothing worked out yet, shows today, the week or the month
    /// (read on their own, quickly) before all time.
    fn refresh(&mut self, cx: &mut Context<Self>) {
        let ws = self.workspace.read(cx);
        let custom = matches!(self.range, Range::Custom { .. }).then_some(self.range);
        let key = Key {
            day: Range::Today.window(&chrono::Local::now()).start,
            turns: ws.turns_finished,
            threads_gen: ws.threads_gen,
            threads: ws.threads.len(),
            latest: ws.threads.iter().map(|t| t.updated_at).max().unwrap_or(0),
            custom,
        };
        if self.computing || self.key.as_ref() == Some(&key) {
            return;
        }
        self.computing = true;
        self.passes += 1;
        let (store, cache) = (ws.store.clone(), ws.basecamp_cache.clone());
        let first = (matches!(self.range, Range::Today | Range::Week | Range::Month)
            && self.summaries.iter().all(Option::is_none)
            && !cache.warm())
        .then_some(self.range);
        let (tx, rx) = async_channel::unbounded::<(bool, Vec<(Range, Summary)>, Option<String>)>();
        let pass = self.passes;
        cx.background_executor()
            .spawn(async move {
                let now = chrono::Local::now();
                let began = std::time::Instant::now();
                if let Some(range) = first {
                    let window = range.window(&now);
                    match basecamp::Gathered::gather_since(&store, window.start, None) {
                        Ok(g) => {
                            _ = tx.send_blocking((
                                false,
                                vec![(
                                    range,
                                    Summary::compute(
                                        range,
                                        &now,
                                        window,
                                        &g.threads,
                                        Streaks::default(),
                                    ),
                                )],
                                None,
                            ))
                        }
                        Err(e) => {
                            tracing::warn!("basecamp: {e:#}");
                            _ = tx.send_blocking((false, vec![], Some(format!("{e:#}"))));
                        }
                    }
                }
                let first_ms = began.elapsed();
                let mut counted = (0, 0);
                let mut failed: Option<String> = None;
                let mut gathered_ms = std::time::Duration::ZERO;
                let all = cache
                    .with(&store, |g| {
                        counted = (g.threads.len(), g.read);
                        gathered_ms = began.elapsed();
                        summaries(g, &now, custom)
                    })
                    .unwrap_or_else(|e| {
                        tracing::warn!("basecamp: {e:#}");
                        failed = Some(format!("{e:#}"));
                        RANGES
                            .into_iter()
                            .chain(custom)
                            .map(|r| {
                                (
                                    r,
                                    Summary::compute(
                                        r,
                                        &now,
                                        r.window(&now),
                                        &[],
                                        Streaks::default(),
                                    ),
                                )
                            })
                            .collect()
                    });
                if crate::perf::on() {
                    let (threads, read) = counted;
                    tracing::info!(
                        "perf: basecamp pass={pass} threads={threads} read={read} first={} gathered={} all={}",
                        crate::perf::ms(first_ms),
                        crate::perf::ms(gathered_ms),
                        crate::perf::ms(began.elapsed())
                    );
                }
                let _ = tx.send_blocking((true, all, failed));
            })
            .detach();
        self._compute = Some(cx.spawn(async move |this, cx| {
            while let Ok((done, found, error)) = rx.recv().await {
                let _ = this.update(cx, |this, cx| {
                    if error.is_some() || done {
                        this.load_error = error;
                    }
                    for (range, summary) in found {
                        this.summaries[range.index()] = Some(Arc::new(summary));
                    }
                    if done {
                        this.computing = false;
                        this.key = Some(key.clone());
                        // What moved while it ran is read now.
                        this.refresh(cx);
                    }
                    cx.notify();
                });
            }
        }));
    }

    fn header(&self, review_unread: bool, cx: &mut Context<Self>) -> AnyElement {
        let this = cx.entity().downgrade();
        let custom = self.custom;
        let current = match self.range {
            Range::Custom { .. } => custom,
            r => r,
        };
        let mut options: Vec<(Range, String)> = Range::PRESETS
            .iter()
            .map(|r| {
                (
                    *r,
                    match r {
                        Range::Today => t!("palette-today"),
                        Range::Week => t!("basecamp-week"),
                        Range::Month => t!("basecamp-month"),
                        Range::All => t!("basecamp-all"),
                        Range::Custom { .. } => t!("palette-custom"),
                    },
                )
            })
            .collect();
        options.push((custom, t!("palette-custom")));
        h_flex()
            .w_full()
            .gap(px(12.))
            .flex_wrap()
            .child(
                div()
                    .flex_none()
                    .text_size(px(text::DISPLAY_S))
                    .font_semibold()
                    .line_height(px(30.))
                    .child(t!("sidebar-basecamp")),
            )
            .child(div().flex_1())
            .child(
                h_flex()
                    .min_w_0()
                    .flex_wrap()
                    .justify_end()
                    .gap(px(12.))
                    .child(ui::segmented(
                        "basecamp-range",
                        options,
                        current,
                        move |r, _, cx| {
                            let _ = this.update(cx, |this, cx| this.set_range(r, cx));
                        },
                        cx,
                    ))
                    .child(
                        Button::new("basecamp-mark-read")
                            .outline()
                            .small()
                            .label(t!("sidebar-mark-all-read"))
                            .disabled(!review_unread)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.workspace.update(cx, |ws, cx| ws.mark_all_read(cx))
                            })),
                    ),
            )
            .into_any_element()
    }

    /// The custom range's days, each with a step back and on.
    fn custom_days(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let Some((a, b)) = self.custom.days() else {
            return div().into_any_element();
        };
        let today = chrono::Local::now().date_naive();
        let day = |d: NaiveDate| {
            let month = crate::time::month(d.month());
            if d.year() == today.year() {
                t!(
                    "basecamp-day-weekday",
                    weekday = weekday(d).shown(),
                    day = d.day(),
                    month = month.shown()
                )
            } else {
                t!(
                    "basecamp-day-year",
                    day = d.day(),
                    month = month.shown(),
                    year = d.year()
                )
            }
        };
        let step = |id: &'static str,
                    icon: IconName,
                    end: bool,
                    by: i64,
                    off: bool,
                    cx: &mut Context<Self>| {
            Button::new(id)
                .ghost()
                .xsmall()
                .icon(icon)
                .disabled(off)
                .on_click(cx.listener(move |this, _, _, cx| this.shift_custom(end, by, cx)))
        };
        let days = (b - a).num_days() + 1;
        h_flex()
            .id("basecamp-custom")
            .test_support()
            .gap(px(6.))
            .text_size(px(text::BODY))
            .child(step(
                "basecamp-custom-from-back",
                IconName::ChevronLeft,
                false,
                -1,
                false,
                cx,
            ))
            .child(div().font_medium().child(day(a)))
            .child(step(
                "basecamp-custom-from-on",
                IconName::ChevronRight,
                false,
                1,
                a >= b,
                cx,
            ))
            .child(
                div()
                    .text_color(theme.muted_foreground)
                    .child(t!("basecamp-days-to")),
            )
            .child(step(
                "basecamp-custom-to-back",
                IconName::ChevronLeft,
                true,
                -1,
                b <= a,
                cx,
            ))
            .child(div().font_medium().child(day(b)))
            .child(step(
                "basecamp-custom-to-on",
                IconName::ChevronRight,
                true,
                1,
                b >= today,
                cx,
            ))
            .child(
                div()
                    .pl(px(6.))
                    .text_color(theme.muted_foreground)
                    .child(t!("basecamp-count-days", count = days)),
            )
            .into_any_element()
    }

    /// What's running now and what needs the user, across every thread: a chip each, which
    /// opens it.
    fn live(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let ws = self.workspace.read(cx);
        let own = |t: &&Thread| t.parent_id.is_none() && !t.editor_chat;
        let running: Vec<Thread> = ws
            .threads
            .iter()
            .filter(own)
            .filter(|t| t.run_state == RunState::Working)
            .cloned()
            .collect();
        let needs: Vec<Thread> = ws
            .threads
            .iter()
            .filter(own)
            .filter(|t| t.run_state == RunState::NeedsYou)
            .cloned()
            .collect();
        let chip = |key: &str, t: &Thread, needs: bool, cx: &mut Context<Self>| {
            let id = t.id.clone();
            h_flex()
                .id(SharedString::from(format!("basecamp-live-{key}-{}", t.id)))
                .test_support()
                .max_w(px(220.))
                .h(px(24.))
                .px(px(8.))
                .gap(px(6.))
                .rounded(px(crate::fluent::control(radius::CONTROL)))
                .text_size(px(text::LABEL))
                .cursor_pointer()
                .hover(|s| s.bg(theme.list_hover))
                .child(
                    div()
                        .flex_none()
                        .size(px(6.))
                        .rounded(px(radius::FULL))
                        .bg(if needs {
                            palette::needs_you(cx)
                        } else {
                            palette::working(cx).opacity(0.7)
                        }),
                )
                .child(div().min_w_0().truncate().child(t.title.clone()))
                .on_click(cx.listener(move |this, _, _, cx| {
                    let id = id.clone();
                    this.workspace
                        .update(cx, |ws, cx| ws.navigate(Route::Thread(id), cx))
                }))
        };
        let label = |text: String, color: Hsla| {
            div()
                .flex_none()
                .text_size(px(text::LABEL))
                .font_medium()
                .text_color(color)
                .child(text)
        };
        let mut row = h_flex()
            .id("basecamp-live")
            .test_support()
            .w_full()
            .flex_wrap()
            .gap(px(4.));
        row = row.child(label(
            match running.len() {
                0 => t!("basecamp-none-running"),
                n => t!("basecamp-running-now", count = n),
            },
            theme.foreground,
        ));
        for t in running.iter().take(4) {
            row = row.child(chip("running", t, false, cx));
        }
        if running.len() > 4 {
            row = row.child(label(
                format!("+{}", running.len() - 4),
                theme.muted_foreground,
            ));
        }
        row = row.child(div().w(px(12.)));
        row = row.child(label(
            match needs.len() {
                0 => t!("basecamp-needs-none"),
                n => t!("basecamp-needs-count", count = n),
            },
            if needs.is_empty() {
                theme.muted_foreground
            } else {
                palette::needs_you_text(cx)
            },
        ));
        for t in needs.iter().take(4) {
            row = row.child(chip("needs", t, true, cx));
        }
        row.into_any_element()
    }

    /// "Needs you" (questions, approvals, plans, failures), then "Needs review" (finished
    /// threads not looked at yet): the workspace's `ready_for_review`, split where it ranks them.
    fn needs(&self, threads: &[Thread], cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let (needs, review): (
            Vec<(&Thread, Option<Waiting>)>,
            Vec<(&Thread, Option<Waiting>)>,
        ) = {
            let ws = self.workspace.read(cx);
            let sub_agents = ws.waiting_on_sub_agents();
            threads
                .iter()
                .map(|t| {
                    let waiting = match t.run_state {
                        RunState::NeedsYou => Some(Waiting::of(ws.pending_request(&t.id))),
                        _ if sub_agents.contains(&t.id) => Some(Waiting::SubAgent),
                        _ if ws.checks_failing(t) => Some(Waiting::Checks),
                        _ => None,
                    };
                    (t, waiting)
                })
                .partition(|(t, waiting)| t.needs_you() || waiting.is_some())
        };
        let projects: HashMap<String, String> = {
            let ws = self.workspace.read(cx);
            threads
                .iter()
                .filter_map(|t| t.project_id.as_ref())
                .filter_map(|p| ws.project(p))
                .map(|p| (p.id.clone(), p.name.clone()))
                .collect()
        };
        let now = self.workspace.read(cx).now();
        let project = |t: &Thread| t.project_id.as_ref().and_then(|p| projects.get(p)).cloned();
        let shown = if self.review_expanded {
            review.len()
        } else {
            review.len().min(REVIEW_ROWS)
        };
        let more = review.len() - shown;
        let needs_rows: Vec<AnyElement> = needs
            .iter()
            .map(|(t, w)| needs_row(t, project(t), *w, now, cx))
            .collect();
        let review_rows: Vec<AnyElement> = review
            .iter()
            .take(shown)
            .map(|(t, w)| needs_row(t, project(t), *w, now, cx))
            .collect();
        v_flex()
            .id("basecamp-needs")
            .test_support()
            .gap(px(24.))
            .child(
                v_flex()
                    .child(section_title(t!("mark-needs-you"), Some(needs.len()), cx))
                    .when(needs.is_empty(), |el| {
                        el.child(
                            div()
                                .py(px(6.))
                                .text_size(px(text::BODY))
                                .text_color(theme.muted_foreground)
                                .child(t!("basecamp-needs-nothing")),
                        )
                    })
                    .when(!needs.is_empty(), |el| el.child(list(needs_rows, cx))),
            )
            .when(!review.is_empty(), |el| {
                el.child(
                    v_flex()
                        .child(section_title(t!("basecamp-review"), Some(review.len()), cx))
                        .child(list(review_rows, cx))
                        .when(
                            more > 0 || (self.review_expanded && review.len() > REVIEW_ROWS),
                            |el| {
                                let label = if more > 0 {
                                    t!("sidebar-show-count-more", count = more)
                                } else {
                                    t!("sidebar-show-less")
                                };
                                el.child(
                                    div()
                                        .id("basecamp-review-more")
                                        .test_support()
                                        .pt(px(6.))
                                        .px(px(8.))
                                        .text_size(px(text::LABEL))
                                        .text_color(theme.muted_foreground)
                                        .cursor_pointer()
                                        .hover(|s| s.text_color(theme.foreground))
                                        .child(label)
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.review_expanded = !this.review_expanded;
                                            cx.notify();
                                        })),
                                )
                            },
                        ),
                )
            })
            .into_any_element()
    }

    /// A figure on a tile: its label, its value, a line under it; a click lists the threads
    /// behind it.
    #[allow(clippy::too_many_arguments)]
    fn tile(
        &self,
        id: impl Into<ElementId>,
        label: String,
        value: String,
        note: Option<String>,
        color: Option<Hsla>,
        click: Option<Click>,
        tip: Option<SharedString>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        v_flex()
            .id(id.into())
            .test_support()
            .size_full()
            .py(px(12.))
            .px(px(12.))
            .gap(px(4.))
            .when_some(tip, |el, tip| el.tip(tip))
            .when(click.is_some(), |el| {
                el.cursor_pointer()
                    .hover(|s| s.bg(theme.foreground.opacity(0.035)))
            })
            .child(
                div()
                    .text_size(px(text::LABEL))
                    .text_color(theme.muted_foreground)
                    .truncate()
                    .child(label),
            )
            .child(
                div()
                    .text_size(px(text::HEADING))
                    .font_medium()
                    .truncate()
                    .when_some(color, |el, c| el.text_color(c))
                    .child(value),
            )
            .children(note.map(|n| {
                div()
                    .text_size(px(text::LABEL))
                    .text_color(theme.muted_foreground)
                    .truncate()
                    .child(n)
            }))
            .when_some(click, |el, click| {
                el.on_click(cx.listener(move |this, _, _, cx| match &click {
                    Click::Pick(pick, title) => this.show_threads(pick.clone(), title.clone(), cx),
                    Click::PickIn(pick, title, range) => {
                        this.show_threads_in(pick.clone(), title.clone(), *range, cx)
                    }
                    Click::Open(id) => {
                        let id = id.clone();
                        this.workspace
                            .update(cx, |ws, cx| ws.navigate(Route::Thread(id), cx))
                    }
                }))
            })
            .into_any_element()
    }

    /// Tiles in a row between hairlines.
    fn tiles(&self, id: &'static str, tiles: Vec<AnyElement>, cx: &App) -> AnyElement {
        let line = cx.theme().foreground.opacity(0.07);
        h_flex()
            .id(id)
            .test_support()
            .w_full()
            .flex_wrap()
            .items_stretch()
            .border_t_1()
            .border_b_1()
            .border_color(line)
            .children(tiles.into_iter().enumerate().map(|(i, t)| {
                div()
                    .flex_1()
                    .min_w(px(120.))
                    .when(i > 0, |el| el.border_l_1().border_color(line))
                    .child(t)
            }))
            .into_any_element()
    }

    /// The range's totals in a row of figures.
    fn totals(&self, recap: &Recap, spend: &Spend, cx: &mut Context<Self>) -> AnyElement {
        // The tokens tile says what its figure counts (cache reads are in it) and how much of the
        // work it covers: a short line under it, all of it in the tooltip.
        // What they cost is the API cost tile's, beside it: the line under the figure says
        // something else, and the tooltip has it all.
        let tokens_line = tokens_tile_note(recap);
        let tip = SharedString::from(t!(
            "basecamp-tokens-tip",
            note = tokens_note(recap, during(recap.window.range)).shown()
        ));
        let when = during(recap.window.range);
        let tiles = vec![
            self.tile(
                ("basecamp-total", 0usize),
                t!("palette-threads"),
                recap.threads.to_string(),
                None,
                None,
                Some(Click::Pick(
                    Pick::All,
                    over(said!("palette-threads"), &when),
                )),
                None,
                cx,
            ),
            self.tile(
                ("basecamp-total", 1usize),
                t!("basecamp-turns"),
                recap.turns.to_string(),
                None,
                None,
                Some(Click::Pick(Pick::All, over(said!("basecamp-turns"), &when))),
                None,
                cx,
            ),
            self.tile(
                ("basecamp-total", 2usize),
                t!("basecamp-tokens"),
                tokens_cell(recap.tokens.total()),
                Some(tokens_line),
                None,
                Some(Click::Pick(
                    Pick::All,
                    over(said!("basecamp-tokens"), &when),
                )),
                Some(tip),
                cx,
            ),
            self.tile(
                ("basecamp-total", 3usize),
                t!("basecamp-api-cost"),
                cost(spend).shown().into_owned(),
                None,
                None,
                Some(Click::Pick(
                    Pick::All,
                    over(said!("basecamp-api-cost"), &when),
                )),
                None,
                cx,
            ),
            self.tile(
                ("basecamp-total", 4usize),
                t!("basecamp-failures"),
                recap.failed.to_string(),
                failure_rate(recap),
                (recap.failed > 0).then(|| palette::red(cx)),
                Some(Click::Pick(
                    Pick::Failed,
                    over(said!("basecamp-failed-turns"), &when),
                )),
                None,
                cx,
            ),
            self.tile(
                ("basecamp-total", 5usize),
                t!("basecamp-agent-time"),
                agent_time(recap.agent_secs),
                None,
                None,
                Some(Click::Pick(
                    Pick::All,
                    over(said!("basecamp-agent-time"), &when),
                )),
                None,
                cx,
            ),
        ];
        self.tiles("basecamp-totals", tiles, cx)
    }

    /// How far the chart's entrance has played (1 at once without motion). It plays when the
    /// chart is first drawn for a range, so again each time Basecamp opens: the moment it started
    /// is kept with the chart's drawing and goes when that does.
    fn entrance(&self, window: &mut Window, cx: &mut Context<Self>) -> f32 {
        if !self.workspace.read(cx).motion(cx) {
            return 1.;
        }
        let now = crate::motion::now(cx);
        let since = window.use_keyed_state(
            SharedString::from(format!(
                "basecamp-chart-enter-{:?}-{:?}",
                self.range, self.metric
            )),
            cx,
            |_, _| now,
        );
        let t = now.saturating_duration_since(*since.read(cx)).as_secs_f32()
            / crate::visualization::entering().as_secs_f32();
        if t < 1. {
            window.request_animation_frame();
        }
        t.min(1.)
    }

    /// An agent's colour on this page (chart segments, legend, table bars): the chart's series
    /// for the agents it draws apart, in order of agent time, the ink for the rest. The one place
    /// it's decided: once trek-palette gives each agent a tint of its own, take it here, so an
    /// agent keeps its colour whatever the range.
    fn agent_color(chart: &Chart, agent: &AgentId, cx: &App) -> Hsla {
        match chart.agents.iter().position(|a| a == agent) {
            Some(i) => palette::series(i, cx),
            None => cx.theme().foreground.opacity(0.35),
        }
    }

    /// The range over time, a bar a stretch, each split by agent in the chart's series, measured
    /// as the metric picked. The stretch under the pointer is spelled out; a click lists its
    /// threads. The bars grow in one after another, as a visualization's do.
    fn chart(&self, chart: &Chart, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let enter = self.entrance(window, cx);
        let theme = cx.theme().clone();
        let metric = chart.measured(self.metric);
        let max = chart.max(metric);
        let total = chart.total(metric);
        let line = match self.hovered.and_then(|i| chart.bars.get(i)) {
            Some(b) => b.detail(),
            None => t!(
                "basecamp-per",
                metric = metric.label(),
                step = chart.step.noun().shown()
            ),
        };
        let n = chart.bars.len();
        let gap = if n > 40 { 1. } else { 3. };
        let colors: Vec<Hsla> = (0..chart.agents.len())
            .map(|i| palette::series(i, cx))
            .chain(chart.others.then(|| theme.foreground.opacity(0.35)))
            .collect();
        let bars = chart
            .bars
            .iter()
            .enumerate()
            .map(|(i, b)| {
                let hovered = self.hovered == Some(i);
                let dim = self.hovered.is_some() && !hovered;
                let grown = crate::visualization::arrive(enter, i, n);
                let value = b.value(metric);
                let frac = if max > 0. {
                    (value / max) as f32 * grown
                } else {
                    0.
                };
                let (pick, title) = (
                    Pick::Span {
                        from: b.start,
                        to: b.end,
                    },
                    b.label.clone(),
                );
                // Bottom up: the first agent at the foot.
                let segments: Vec<AnyElement> = b
                    .segments
                    .iter()
                    .enumerate()
                    .rev()
                    .filter(|(_, s)| s.value(metric) > 0.)
                    .map(|(k, s)| {
                        div()
                            .w_full()
                            .h(relative(
                                (s.value(metric) / value.max(f64::MIN_POSITIVE)) as f32,
                            ))
                            .min_h(px(1.))
                            .bg(colors
                                .get(k)
                                .copied()
                                .unwrap_or(theme.foreground.opacity(0.35))
                                .opacity(if dim { 0.45 } else { 1. }))
                            .into_any_element()
                    })
                    .collect();
                div()
                    .id(("basecamp-bar", i))
                    .test_support()
                    .flex_1()
                    .min_w(px(1.))
                    .h_full()
                    .flex()
                    .flex_col()
                    .justify_end()
                    .items_center()
                    .cursor_pointer()
                    .when(hovered, |el| el.bg(theme.foreground.opacity(0.04)))
                    .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                        let next = if *hovered {
                            Some(i)
                        } else {
                            this.hovered.filter(|h| *h != i)
                        };
                        if next != this.hovered {
                            this.hovered = next;
                            cx.notify();
                        }
                    }))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.show_threads(pick.clone(), title.clone(), cx)
                    }))
                    .when(value > 0., |el| {
                        el.child(
                            v_flex()
                                .id(("basecamp-bar-fill", i))
                                .test_support()
                                .w_full()
                                .max_w(px(MAX_BAR))
                                .h(relative(frac))
                                .min_h(px(2. * grown))
                                .justify_end()
                                .overflow_hidden()
                                // scale: ok, a chart's bar
                                .rounded_t(px(2.))
                                .children(segments),
                        )
                    })
            })
            .collect::<Vec<_>>();
        let mut ticks = chart.ticks.iter().peekable();
        let labels = (0..n)
            .map(|i| {
                let label = ticks
                    .next_if(|(at, _)| *at == i)
                    .map(|(_, l)| l.shown().into_owned());
                // Wider than its bar, a label hangs over its neighbours, centred on its own.
                div()
                    .flex_1()
                    .min_w(px(1.))
                    .flex()
                    .justify_center()
                    .when_some(label, |el, l| {
                        el.child(div().flex_none().whitespace_nowrap().child(l))
                    })
            })
            .collect::<Vec<_>>();
        let this = cx.entity().downgrade();
        let legend = chart
            .agents
            .iter()
            .enumerate()
            .map(|(i, a)| (colors[i], a.display_name()))
            .chain(
                chart
                    .others
                    .then(|| (theme.foreground.opacity(0.35), t!("basecamp-others"))),
            )
            .map(|(c, name)| {
                h_flex()
                    .gap(px(6.))
                    .child(
                        div()
                            .size(px(8.))
                            // scale: ok, a legend's swatch
                            .rounded(px(2.))
                            .bg(c),
                    )
                    .child(name)
            });
        v_flex()
            .id("basecamp-trend")
            .test_support()
            .gap(px(8.))
            .child(
                h_flex()
                    .gap(px(12.))
                    .flex_wrap()
                    .child(
                        div()
                            .text_size(px(text::TITLE))
                            .font_semibold()
                            .child(t!("basecamp-over-time")),
                    )
                    .child(div().flex_1())
                    .child(ui::segmented(
                        "basecamp-metric",
                        Metric::ALL.iter().map(|m| (*m, m.label())).collect(),
                        metric,
                        move |m, _, cx| {
                            let _ = this.update(cx, |this, cx| this.set_metric(m, cx));
                        },
                        cx,
                    )),
            )
            .child(
                h_flex()
                    .text_size(px(text::BODY))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_color(theme.muted_foreground)
                            .child(line),
                    )
                    .child(div().font_medium().child(metric_value(metric, total))),
            )
            .child(
                h_flex()
                    .id("basecamp-chart")
                    .test_support()
                    .w_full()
                    .h(px(CHART_HEIGHT))
                    .items_end()
                    .gap(px(gap))
                    .border_b_1()
                    .border_color(theme.foreground.opacity(0.12))
                    .children(bars),
            )
            .child(
                h_flex()
                    .w_full()
                    .gap(px(gap))
                    .text_size(px(text::META))
                    .text_color(theme.muted_foreground)
                    .children(labels),
            )
            .child(
                h_flex()
                    .flex_wrap()
                    .gap(px(12.))
                    .text_size(px(text::LABEL))
                    .text_color(theme.muted_foreground)
                    .children(legend),
            )
            .into_any_element()
    }

    /// A project's colour on this page (its table bar): its own (`ui::project_tint`, as its
    /// badge has it), or the ink for a row with no project.
    fn project_color(project: Option<(&str, &ui::ProjectLook)>, cx: &App) -> Hsla {
        match project {
            Some((name, look)) => ui::project_tint(name, look, cx),
            None => cx.theme().foreground.opacity(0.45),
        }
    }

    /// A table of `rows` under `title`: the name with a bar for its share of the agent time
    /// (else the tokens), then threads, turns, agent time, tokens, cost and failures. A click on
    /// a row lists its threads.
    fn table(
        &self,
        id: &'static str,
        title: String,
        name: String,
        rows: &[Row],
        chart: &Chart,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        let line = theme.foreground.opacity(0.07);
        let number = |text: String| {
            div()
                .w(px(NUMBER_WIDTH))
                .flex_shrink(1.)
                .min_w(px(NUMBER_MIN_WIDTH))
                .text_right()
                .truncate()
                .child(text)
        };
        let header = h_flex()
            .h(px(28.))
            .px(px(8.))
            .text_size(px(text::LABEL))
            .text_color(theme.muted_foreground)
            .border_b_1()
            .border_color(line)
            .child(div().flex_1().min_w(px(NAME_MIN_WIDTH)).child(name))
            .children(
                [
                    t!("palette-threads"),
                    t!("basecamp-turns"),
                    t!("basecamp-agent-time"),
                    t!("basecamp-tokens"),
                    t!("basecamp-api-cost"),
                    t!("basecamp-failures"),
                ]
                .map(number),
            );
        let by_time = rows.iter().any(|r| r.agent_secs > 0);
        let most = rows
            .iter()
            .map(|r| if by_time { r.agent_secs } else { r.tokens })
            .max()
            .unwrap_or(0)
            .max(1);
        let when = during(self.range);
        let body: Vec<AnyElement> = rows
            .iter()
            .enumerate()
            .map(|(i, r)| {
                let ws = self.workspace.read(cx);
                let badge = match (&r.agent, &r.project) {
                    (Some(agent), _) => Some(ui::agent_logo(agent, px(14.), cx)),
                    (None, Some(id)) => {
                        let look = ws
                            .project(id)
                            .map(|p| ws.project_look(&p.path))
                            .unwrap_or_default();
                        Some(ui::project_badge(&r.label, &look, cx))
                    }
                    (None, None) => None,
                };
                let share = (if by_time { r.agent_secs } else { r.tokens }) as f32 / most as f32;
                let color = match &r.agent {
                    Some(a) => Self::agent_color(chart, a, cx),
                    None => {
                        let project = r.project.as_deref().and_then(|id| ws.project(id));
                        let look = project.map(|p| ws.project_look(&p.path));
                        Self::project_color(project.map(|p| p.name.as_str()).zip(look.as_ref()), cx)
                    }
                };
                let pick = match (id, &r.agent) {
                    ("basecamp-agent", Some(a)) => Pick::Agent(a.clone()),
                    ("basecamp-model", Some(a)) => Pick::Model {
                        agent: a.clone(),
                        model: r.model.clone(),
                    },
                    _ => Pick::Project(r.project.clone()),
                };
                let name = r.name();
                let title = over(name.clone(), &when);
                h_flex()
                    .id((id, i))
                    .test_support()
                    .h(px(36.))
                    .px(px(8.))
                    .text_size(px(text::BODY))
                    .border_b_1()
                    .border_color(line)
                    .cursor_pointer()
                    .hover(|s| s.bg(theme.list_hover))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w(px(NAME_MIN_WIDTH))
                            .gap(px(4.))
                            .child(
                                h_flex()
                                    .id(SharedString::from(format!("{id}-name-{i}")))
                                    .test_support()
                                    .gap(px(8.))
                                    .children(badge)
                                    .child(
                                        div().min_w_0().truncate().child(name.shown().into_owned()),
                                    ),
                            )
                            .child(
                                div()
                                    .w_full()
                                    .max_w(px(220.))
                                    .h(px(3.))
                                    .rounded(px(radius::FULL))
                                    .bg(theme.foreground.opacity(0.06))
                                    .child(
                                        div()
                                            .h_full()
                                            .w(relative(share.clamp(0., 1.)))
                                            .rounded(px(radius::FULL))
                                            .bg(color),
                                    ),
                            ),
                    )
                    .child(number(r.threads.to_string()))
                    .child(number(r.turns.to_string()))
                    .child(number(if r.agent_secs > 0 {
                        agent_time(r.agent_secs)
                    } else {
                        "—".to_string()
                    }))
                    .child(number(tokens_cell(r.tokens)))
                    .child(number(cost(&r.spend).shown().into_owned()))
                    .child(
                        number(r.failed.to_string())
                            .when(r.failed > 0, |el| el.text_color(palette::red(cx))),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.show_threads(pick.clone(), title.clone(), cx)
                    }))
                    .into_any_element()
            })
            .collect();
        v_flex()
            .child(section_title(title, None, cx))
            .child(v_flex().child(header).children(body))
            .into_any_element()
    }

    /// This Mac's numbers, then each paired machine's threads active in the range (their numbers
    /// stay on the machine).
    fn machines(&self, s: &Summary, cx: &mut Context<Self>) -> Option<AnyElement> {
        let theme = cx.theme().clone();
        let window = s.recap.window;
        let others: Vec<(String, usize, usize, bool)> = self
            .workspace
            .read(cx)
            .machines
            .list
            .iter()
            .map(|m| {
                let active = m
                    .threads
                    .iter()
                    .filter(|t| t.parent_id.is_none() && window.contains(t.updated_at))
                    .count();
                let running = m
                    .threads
                    .iter()
                    .filter(|t| t.run_state == RunState::Working)
                    .count();
                (m.entry.name.clone(), active, running, m.reachable())
            })
            .collect();
        if others.is_empty() {
            return None;
        }
        let line = theme.foreground.opacity(0.07);
        let row = |i: usize, name: String, figure: String, note: String| {
            h_flex()
                .id(("basecamp-machine", i))
                .test_support()
                .h(px(32.))
                .px(px(8.))
                .gap(px(8.))
                .text_size(px(text::BODY))
                .border_b_1()
                .border_color(line)
                .child(div().flex_1().min_w_0().truncate().child(name))
                .child(
                    div()
                        .text_size(px(text::LABEL))
                        .text_color(theme.muted_foreground)
                        .child(note),
                )
                .child(div().min_w(px(NUMBER_WIDTH)).text_right().child(figure))
        };
        let when = during(self.range);
        let title = over(said!("machine-this-computer"), &when);
        let mut list = v_flex().border_t_1().border_color(line).child(
            row(
                0,
                t!("machine-this-computer"),
                agent_time(s.recap.agent_secs),
                t!("basecamp-count-threads", count = s.recap.threads),
            )
            .cursor_pointer()
            .hover(|el| el.bg(theme.list_hover))
            .on_click(
                cx.listener(move |this, _, _, cx| this.show_threads(Pick::All, title.clone(), cx)),
            ),
        );
        for (i, (name, active, running, up)) in others.into_iter().enumerate() {
            let note = if up {
                t!("basecamp-machine-running", count = running)
            } else {
                t!("composer-offline")
            };
            list = list.child(
                row(
                    i + 1,
                    name,
                    t!("basecamp-count-threads", count = active),
                    note,
                )
                .tip(t!("basecamp-machine-tip")),
            );
        }
        Some(
            v_flex()
                .child(section_title(t!("mobile-machines"), None, cx))
                .child(list)
                .into_any_element(),
        )
    }

    /// The threads that took the longest and the ones that cost the most, side by side.
    fn top_threads(&self, i: &Insights, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let line = theme.foreground.opacity(0.07);
        let list = |key: &'static str,
                    title: String,
                    rows: &[insights::ThreadFigure],
                    figure: &dyn Fn(&insights::ThreadFigure) -> String,
                    cx: &mut Context<Self>| {
            let body: Vec<AnyElement> = rows
                .iter()
                .enumerate()
                .map(|(n, r)| {
                    let id = r.id.clone();
                    h_flex()
                        .id((key, n))
                        .test_support()
                        .h(px(32.))
                        .px(px(8.))
                        .gap(px(8.))
                        .text_size(px(text::BODY))
                        .border_b_1()
                        .border_color(line)
                        .cursor_pointer()
                        .hover(|s| s.bg(theme.list_hover))
                        .child(ui::agent_logo(&r.agent, px(14.), cx))
                        .child(div().flex_1().min_w_0().truncate().child(r.title.clone()))
                        .children(r.project.clone().map(|p| {
                            div()
                                .max_w(px(120.))
                                .flex_none()
                                .truncate()
                                .text_size(px(text::LABEL))
                                .text_color(theme.muted_foreground)
                                .child(p)
                        }))
                        .child(div().flex_none().font_medium().child(figure(r)))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let id = id.clone();
                            this.workspace
                                .update(cx, |ws, cx| ws.navigate(Route::Thread(id), cx))
                        }))
                        .into_any_element()
                })
                .collect();
            v_flex()
                .flex_1()
                .min_w(px(300.))
                .child(section_title(title, None, cx))
                .child(v_flex().border_t_1().border_color(line).children(body))
                .when(rows.is_empty(), |el| {
                    el.child(
                        div()
                            .py(px(6.))
                            .text_size(px(text::BODY))
                            .text_color(theme.muted_foreground)
                            .child(t!("managers-activity-none")),
                    )
                })
        };
        h_flex()
            .id("basecamp-top")
            .test_support()
            .w_full()
            .flex_wrap()
            .items_start()
            .gap(px(24.))
            .child(list(
                "basecamp-top-time",
                t!("basecamp-top-time"),
                &i.top_by_time,
                &|r| agent_time(r.agent_secs),
                cx,
            ))
            .child(list(
                "basecamp-top-cost",
                t!("basecamp-top-cost"),
                &i.top_by_cost,
                &|r| crate::cost::usd(r.usd),
                cx,
            ))
            .into_any_element()
    }

    /// How the work went: the turns' outcomes as one bar, figures about the turns and their
    /// changes, and the tool calls by kind.
    fn work(&self, i: &Insights, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let when = during(self.range);
        let turns = i.turns().max(1) as f32;
        let parts = [
            (
                "finished",
                t!("basecamp-finished"),
                said!("basecamp-finished-turns"),
                i.finished,
                palette::series(2, cx),
                Pick::Finished,
            ),
            (
                "failed",
                t!("basecamp-failed"),
                said!("basecamp-failed-turns"),
                i.failed,
                palette::red(cx),
                Pick::Failed,
            ),
            (
                "stopped",
                t!("basecamp-stopped"),
                said!("basecamp-stopped-turns"),
                i.stopped,
                theme.foreground.opacity(0.35),
                Pick::Stopped,
            ),
        ];
        let bar = h_flex()
            .id("basecamp-outcomes-bar")
            .test_support()
            .w_full()
            .h(px(10.))
            .gap(px(2.))
            .rounded(px(radius::FULL))
            .overflow_hidden()
            .bg(theme.foreground.opacity(0.06))
            .children(
                parts
                    .iter()
                    .filter(|p| p.3 > 0)
                    .map(|p| div().h_full().w(relative(p.3 as f32 / turns)).bg(p.4)),
            );
        let legend = h_flex().flex_wrap().gap(px(16.)).children(parts.iter().map(
            |(key, label, title, n, color, pick)| {
                let (pick, title) = (pick.clone(), over(title.clone(), &when));
                h_flex()
                    .id(SharedString::from(format!("basecamp-outcome-{key}")))
                    .test_support()
                    .gap(px(6.))
                    .text_size(px(text::BODY))
                    .cursor_pointer()
                    .hover(|s| s.text_color(theme.foreground))
                    .child(div().size(px(8.)).rounded(px(radius::FULL)).bg(*color))
                    .child(
                        div()
                            .text_color(theme.muted_foreground)
                            .child(label.clone()),
                    )
                    .child(div().font_medium().child(n.to_string()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.show_threads(pick.clone(), title.clone(), cx)
                    }))
            },
        ));
        let longest = i.longest.clone();
        let tiles = vec![
            self.tile(
                ("basecamp-work", 0usize),
                t!("basecamp-average-turn"),
                if i.turns() > 0 {
                    agent_time(i.average_turn_secs())
                } else {
                    "—".into()
                },
                Some(t!("basecamp-count-turns", count = i.turns())),
                None,
                Some(Click::Pick(Pick::All, over(said!("basecamp-turns"), &when))),
                None,
                cx,
            ),
            self.tile(
                ("basecamp-work", 1usize),
                t!("basecamp-longest-turn"),
                longest
                    .as_ref()
                    .map_or("—".into(), |(secs, _)| agent_time(*secs as u64)),
                None,
                None,
                longest.map(|(_, id)| Click::Open(id)),
                Some(t!("basecamp-longest-turn-tip").into()),
                cx,
            ),
            self.tile(
                ("basecamp-work", 2usize),
                t!("settings-subagents"),
                i.sub_agents.to_string(),
                None,
                None,
                Some(Click::Pick(
                    Pick::SubAgents,
                    over(said!("settings-subagents"), &when),
                )),
                None,
                cx,
            ),
            self.tile(
                ("basecamp-work", 3usize),
                t!("basecamp-files"),
                i.files.to_string(),
                Some(format!("+{} −{}", i.lines_added, i.lines_removed)),
                None,
                Some(Click::Pick(
                    Pick::Lines,
                    over(said!("basecamp-lines"), &when),
                )),
                Some(t!("basecamp-files-tip").into()),
                cx,
            ),
            self.tile(
                ("basecamp-work", 4usize),
                t!("settings-project-pull-requests"),
                i.prs_opened.to_string(),
                Some(t!("basecamp-prs-merged", count = i.prs_merged)),
                None,
                Some(Click::Pick(
                    Pick::PrsOpened,
                    over(said!("basecamp-prs-opened"), &when),
                )),
                Some(t!("basecamp-prs-tip").into()),
                cx,
            ),
        ];
        // The tool calls by kind, most first.
        let mut kinds: Vec<(ToolKind, usize)> = ToolKind::ALL
            .iter()
            .map(|k| (*k, i.tool_count(*k)))
            .filter(|(_, n)| *n > 0)
            .collect();
        kinds.sort_by_key(|k| std::cmp::Reverse(k.1));
        let most = kinds.first().map_or(1, |k| k.1).max(1);
        let tools = kinds.into_iter().enumerate().map(|(n, (kind, count))| {
            let name = tool_name(kind);
            let title = over(name.clone(), &when);
            h_flex()
                .id(("basecamp-tool", n))
                .test_support()
                .h(px(24.))
                .gap(px(8.))
                .text_size(px(text::BODY))
                .cursor_pointer()
                .hover(|s| s.bg(theme.list_hover))
                .child(
                    div()
                        .w(px(110.))
                        .flex_none()
                        .truncate()
                        .child(name.shown().into_owned()),
                )
                .child(
                    div().flex_1().h(px(8.)).child(
                        div()
                            .h_full()
                            .w(relative(count as f32 / most as f32))
                            .min_w(px(2.))
                            // scale: ok, a chart's bar
                            .rounded(px(2.))
                            .bg(palette::series(3, cx)),
                    ),
                )
                .child(
                    div()
                        .w(px(56.))
                        .text_right()
                        .font_medium()
                        .child(count.to_string()),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.show_threads(Pick::Tool(kind), title.clone(), cx)
                }))
        });
        let calls = t!("basecamp-count-calls", count = i.tool_calls());
        let tool_note = match (i.tools_failed, i.tools_denied) {
            (0, 0) => calls,
            (f, d) => t!(
                "basecamp-tool-calls-short",
                calls = calls,
                failed = f,
                denied = d
            ),
        };
        v_flex()
            .id("basecamp-work")
            .test_support()
            .gap(px(12.))
            .child(section_title(t!("basecamp-work"), None, cx))
            .child(bar)
            .child(legend)
            .child(self.tiles("basecamp-work-tiles", tiles, cx))
            .child(
                v_flex()
                    .id("basecamp-tools")
                    .test_support()
                    .gap(px(2.))
                    .child(
                        h_flex()
                            .text_size(px(text::BODY))
                            .child(div().font_medium().child(t!("basecamp-tool-calls")))
                            .child(div().flex_1())
                            .child(
                                div()
                                    .text_size(px(text::LABEL))
                                    .text_color(theme.muted_foreground)
                                    .child(tool_note),
                            ),
                    )
                    .children(tools),
            )
            .into_any_element()
    }

    /// The user and the agents: how long agents waited on them, approvals, when they work, and
    /// days in a row.
    fn together(&self, s: &Summary, cx: &mut Context<Self>) -> AnyElement {
        let i = &s.insights;
        let w = &i.waits;
        let when = during(self.range);
        let wait = |ms: i64| {
            if w.count == 0 {
                "—".to_string()
            } else {
                waited(ms)
            }
        };
        let tiles = vec![
            self.tile(
                ("basecamp-you", 0usize),
                t!("basecamp-waited"),
                wait(w.median_ms),
                Some(t!("basecamp-waited-median", count = w.count)),
                None,
                Some(Click::Pick(
                    Pick::Waited,
                    over(said!("basecamp-waited"), &when),
                )),
                Some(t!("basecamp-waited-tip").into()),
                cx,
            ),
            self.tile(
                ("basecamp-you", 1usize),
                t!("basecamp-waited-average"),
                wait(w.average_ms()),
                Some(t!("basecamp-longest", time = wait(w.longest_ms))),
                None,
                Some(Click::Pick(
                    Pick::Waited,
                    over(said!("basecamp-waited"), &when),
                )),
                None,
                cx,
            ),
            self.tile(
                ("basecamp-you", 2usize),
                t!("onboarding-step-approvals"),
                w.approvals.to_string(),
                Some(t!(
                    "basecamp-approvals-note",
                    allowed = w.allowed,
                    denied = w.denied
                )),
                None,
                Some(Click::Pick(
                    Pick::Approvals,
                    over(said!("onboarding-step-approvals"), &when),
                )),
                None,
                cx,
            ),
            self.tile(
                ("basecamp-you", 3usize),
                t!("basecamp-streak"),
                t!("basecamp-count-days", count = s.streaks.current),
                Some(t!(
                    "basecamp-longest",
                    time = t!("basecamp-count-days", count = s.streaks.longest)
                )),
                None,
                s.streaks.current_from.map(|from| {
                    let (a, b) = day_span(from, s.streaks.current);
                    Click::PickIn(
                        Pick::Span { from: a, to: b },
                        said!("basecamp-streak-title"),
                        Range::All,
                    )
                }),
                Some(t!("basecamp-streak-tip").into()),
                cx,
            ),
            self.tile(
                ("basecamp-you", 4usize),
                t!("basecamp-active-days"),
                i.active_days.to_string(),
                Some(when.shown().into_owned()),
                None,
                Some(Click::Pick(
                    Pick::All,
                    over(said!("palette-threads"), &when),
                )),
                None,
                cx,
            ),
        ];
        v_flex()
            .id("basecamp-together")
            .test_support()
            .gap(px(12.))
            .child(section_title(t!("basecamp-together"), None, cx))
            .child(self.tiles("basecamp-you-tiles", tiles, cx))
            .child(self.heatmap(i, cx))
            .into_any_element()
    }

    /// When the user works: prompts by weekday and hour, deeper for more. A click on an hour
    /// lists its threads.
    fn heatmap(&self, i: &Insights, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let max = i.heat_max().max(1) as f32;
        let hue = palette::series(0, cx);
        let day = |d: usize| said!("time-weekday", weekday = d + 1);
        let when = during(self.range);
        let rows = (0..7).map(|d| {
            h_flex()
                .gap(px(2.))
                .child(
                    div()
                        .w(px(32.))
                        .flex_none()
                        .text_size(px(text::META))
                        .text_color(theme.muted_foreground)
                        .child(day(d).shown().into_owned()),
                )
                .children((0..24).map(|h| {
                    let n = i.heatmap[d][h];
                    let hour = day(d).and(" ", hour_name(h as u32));
                    let prompts = t!("basecamp-count-prompts", count = n);
                    let tip = SharedString::from(format!("{} · {prompts}", hour.shown()));
                    let title = over(hour, &when);
                    div()
                        .id(("basecamp-heat", d * 24 + h))
                        .test_support()
                        .flex_1()
                        .min_w(px(6.))
                        .max_w(px(HEAT_CELL * 2.))
                        .h(px(HEAT_CELL))
                        // scale: ok, a heatmap's cell
                        .rounded(px(2.))
                        .bg(if n == 0 {
                            theme.foreground.opacity(0.05)
                        } else {
                            hue.opacity(0.22 + 0.78 * (n as f32 / max))
                        })
                        .tip(tip)
                        .when(n > 0, |el| {
                            el.cursor_pointer()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.show_threads(
                                        Pick::Hour {
                                            weekday: d as u8,
                                            hour: h as u8,
                                        },
                                        title.clone(),
                                        cx,
                                    )
                                }))
                        })
                }))
        });
        let axis = h_flex()
            .gap(px(2.))
            .text_size(px(text::META))
            .text_color(theme.muted_foreground)
            .child(div().w(px(32.)).flex_none())
            .children((0..24).map(|h| {
                div()
                    .flex_1()
                    .min_w(px(6.))
                    .max_w(px(HEAT_CELL * 2.))
                    .when(h % 6 == 0, |el| {
                        el.child(
                            div()
                                .whitespace_nowrap()
                                .child(hour_name(h).shown().into_owned()),
                        )
                    })
            }));
        v_flex()
            .id("basecamp-heatmap")
            .test_support()
            .gap(px(2.))
            .child(
                div()
                    .pb(px(4.))
                    .text_size(px(text::BODY))
                    .font_medium()
                    .child(t!("basecamp-heat")),
            )
            .children(rows)
            .child(axis)
            .into_any_element()
    }

    /// Each signed-in plan's windows as the agent last reported them (how much is used, when it
    /// resets), and how much of the range's tokens were read from a cache.
    fn plans(&self, i: &Insights, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let ws = self.workspace.read(cx);
        let shown: Vec<String> = ws.usage_shown().iter().map(AgentId::key).collect();
        let mut agents: Vec<(String, trek_agents::AgentStatus)> = ws
            .agent_status
            .iter()
            .filter(|(k, s)| !s.limits.is_empty() && shown.contains(k))
            .map(|(k, s)| (k.clone(), s.clone()))
            .collect();
        agents.sort_by(|a, b| a.0.cmp(&b.0));
        let line = theme.foreground.opacity(0.07);
        let cards =
            agents.into_iter().enumerate().map(|(n, (key, status))| {
                let agent = AgentId::from_key(&key);
                let name = status.plan.clone().unwrap_or_else(|| agent.display_name());
                v_flex()
                    .id(("basecamp-plan", n))
                    .test_support()
                    .flex_1()
                    .min_w(px(260.))
                    .p(px(12.))
                    .gap(px(8.))
                    .rounded(px(crate::fluent::surface(radius::CARD)))
                    .border_1()
                    .border_color(line)
                    .child(
                        h_flex()
                            .gap(px(8.))
                            .text_size(px(text::BODY))
                            .font_medium()
                            .child(ui::agent_logo(&agent, px(14.), cx))
                            .child(name),
                    )
                    .children(status.limits.iter().map(|l| {
                        let left = crate::limit_bar::remaining(l.percent);
                        let percent = format!("{left:.0}");
                        let tint = crate::limit_bar::tint(left, theme.muted_foreground, cx);
                        let left_note = match l.resets_at {
                            Some(at) => t!(
                                "hub-usage-resets",
                                left = percent,
                                when = crate::time::until(at).shown()
                            ),
                            None => t!("usage-left", left = percent),
                        };
                        v_flex()
                            .gap(px(4.))
                            .child(
                                h_flex()
                                    .gap(px(8.))
                                    .text_size(px(text::LABEL))
                                    .child(div().flex_1().truncate().child(
                                        trek_agents::limits::limit_name(l).shown().into_owned(),
                                    ))
                                    .child(div().text_color(tint).child(left_note)),
                            )
                            .child(
                                div()
                                    .w_full()
                                    .h(px(6.))
                                    .rounded(px(radius::FULL))
                                    .bg(theme.foreground.opacity(0.07))
                                    .child(
                                        div()
                                            .h_full()
                                            .w(relative(left / 100.))
                                            .rounded(px(radius::FULL))
                                            .bg(crate::limit_bar::tint(
                                                left,
                                                theme.foreground.opacity(0.7),
                                                cx,
                                            )),
                                    ),
                            )
                    }))
            });
        let cards: Vec<_> = cards.collect();
        let when = during(self.range);
        let cache = self.tile(
            "basecamp-cache",
            t!("basecamp-cache"),
            i.cache_share().map_or("—".into(), |p| format!("{p:.0}%")),
            Some(t!(
                "composer-switch-size",
                tokens = fmt_tokens(i.cache_read),
                budget = fmt_tokens(i.tokens)
            )),
            None,
            Some(Click::Pick(
                Pick::Cached,
                over(said!("basecamp-cache-reads"), &when),
            )),
            Some(t!("basecamp-cache-tip").into()),
            cx,
        );
        let cache = div()
            .flex_none()
            .min_w(px(180.))
            .rounded(px(crate::fluent::surface(radius::CARD)))
            .border_1()
            .border_color(line)
            .child(cache);
        let none = cards.is_empty();
        v_flex()
            .id("basecamp-plans")
            .test_support()
            .gap(px(8.))
            .child(section_title(t!("basecamp-plans"), None, cx))
            .child(
                h_flex()
                    .w_full()
                    .flex_wrap()
                    .items_start()
                    .gap(px(12.))
                    .children(cards)
                    .child(cache),
            )
            .when(none, |el| {
                el.child(
                    div()
                        .text_size(px(text::LABEL))
                        .text_color(theme.muted_foreground)
                        .child(t!("basecamp-plans-none")),
                )
            })
            .into_any_element()
    }

    /// The threads behind the figure clicked, over the page's right side.
    fn drawer(&self, p: &Picking, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let line = theme.foreground.opacity(0.07);
        let body: AnyElement = match &p.found {
            None => div()
                .p(px(16.))
                .text_size(px(text::BODY))
                .text_color(theme.muted_foreground)
                .child(t!("basecamp-finding"))
                .into_any_element(),
            Some(found) if found.is_empty() => div()
                .p(px(16.))
                .text_size(px(text::BODY))
                .text_color(theme.muted_foreground)
                .child(t!("basecamp-no-threads"))
                .into_any_element(),
            Some(found) => v_flex()
                .children(found.iter().enumerate().map(|(n, t)| {
                    let id = t.id.clone();
                    let figures = picked_figures(&p.pick, t);
                    h_flex()
                        .id(("basecamp-picked", n))
                        .test_support()
                        .px(px(16.))
                        .py(px(8.))
                        .gap(px(8.))
                        .border_b_1()
                        .border_color(line)
                        .cursor_pointer()
                        .hover(|s| s.bg(theme.list_hover))
                        .child(ui::agent_logo(&t.agent, px(14.), cx))
                        .child(
                            v_flex()
                                .flex_1()
                                .min_w_0()
                                .child(
                                    div()
                                        .text_size(px(text::BODY))
                                        .truncate()
                                        .child(t.title.clone()),
                                )
                                .child(
                                    div()
                                        .text_size(px(text::LABEL))
                                        .text_color(theme.muted_foreground)
                                        .truncate()
                                        .child(
                                            [
                                                t.project.clone(),
                                                t.sub_agent.then(|| t!("workers-one")),
                                                Some(t!("basecamp-count-turns", count = t.turns)),
                                            ]
                                            .into_iter()
                                            .flatten()
                                            .collect::<Vec<_>>()
                                            .join(" · "),
                                        ),
                                )
                                // Why its turns failed, on the failures list.
                                .children(t.reasons.iter().take(REASONS_SHOWN).enumerate().map(
                                    |(i, (why, n))| {
                                        let why = why.shown().into_owned();
                                        let text = if *n > 1 {
                                            format!("{n}× {why}")
                                        } else {
                                            why.clone()
                                        };
                                        div()
                                            .id(("basecamp-picked-reason", i))
                                            .test_support()
                                            .tip(SharedString::from(why))
                                            .pt(px(2.))
                                            .text_size(px(text::LABEL))
                                            .text_color(palette::red(cx).opacity(0.9))
                                            .line_clamp(2)
                                            .child(text)
                                    },
                                ))
                                .when(t.reasons.len() > REASONS_SHOWN, |el| {
                                    el.child(
                                        div()
                                            .text_size(px(text::LABEL))
                                            .text_color(theme.muted_foreground)
                                            .child(t!(
                                                "viz-and-more",
                                                count = t.reasons.len() - REASONS_SHOWN
                                            )),
                                    )
                                }),
                        )
                        .child(
                            div()
                                .flex_none()
                                .text_size(px(text::LABEL))
                                .text_right()
                                .child(figures.join(" · ")),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let id = id.clone();
                            this.workspace
                                .update(cx, |ws, cx| ws.navigate(Route::Thread(id), cx))
                        }))
                }))
                .into_any_element(),
        };
        let count = p
            .found
            .as_ref()
            .map(|f| t!("basecamp-count-threads", count = f.len()));
        v_flex()
            .id("basecamp-drawer")
            .test_support()
            .absolute()
            .top_0()
            .right_0()
            .bottom_0()
            .w(px(DRAWER_WIDTH))
            .max_w_full()
            .bg(theme.background)
            .border_l_1()
            .border_color(theme.border)
            .shadow_lg()
            .occlude()
            .child(
                h_flex()
                    .px(px(16.))
                    .py(px(12.))
                    .gap(px(8.))
                    .border_b_1()
                    .border_color(line)
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .text_size(px(text::TITLE))
                                    .font_medium()
                                    .truncate()
                                    .child(p.title.shown().into_owned()),
                            )
                            .children(count.map(|c| {
                                div()
                                    .text_size(px(text::LABEL))
                                    .text_color(theme.muted_foreground)
                                    .child(c)
                            })),
                    )
                    .child(
                        Button::new("basecamp-drawer-close")
                            .ghost()
                            .small()
                            .icon(IconName::Close)
                            .tooltip(t!("palette-close"))
                            .on_click(cx.listener(|this, _, _, cx| this.close_threads(cx))),
                    ),
            )
            .child(
                div()
                    .id("basecamp-drawer-list")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(body),
            )
            .into_any_element()
    }

    /// Nothing done in this range yet.
    /// The history couldn't be read: say so, and offer another try, rather than an empty page.
    fn load_failed(&self, why: &str, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let short: String = why
            .lines()
            .next()
            .unwrap_or_default()
            .chars()
            .take(160)
            .collect();
        h_flex()
            .id("basecamp-load-failed")
            .test_support()
            .gap(px(16.))
            .py(px(12.))
            .border_t_1()
            .border_b_1()
            .border_color(theme.foreground.opacity(0.07))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(px(text::BODY))
                    .text_color(palette::caution(cx))
                    .child(t!("basecamp-not-read", why = short)),
            )
            .child(
                Button::new("basecamp-try-again")
                    .outline()
                    .small()
                    .label(t!("connections-try-again"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.key = None;
                        this.refresh(cx);
                    })),
            )
            .into_any_element()
    }

    fn empty(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let text = match self.range {
            Range::Today => t!("basecamp-empty-today"),
            Range::Week => t!("basecamp-empty-week"),
            Range::Month => t!("basecamp-empty-month"),
            Range::All => t!("basecamp-empty-all"),
            Range::Custom { .. } => t!("basecamp-empty-custom"),
        };
        h_flex()
            .id("basecamp-empty")
            .test_support()
            .gap(px(16.))
            .py(px(12.))
            .border_t_1()
            .border_b_1()
            .border_color(theme.foreground.opacity(0.07))
            .child(
                div()
                    .flex_1()
                    .text_size(px(text::BODY))
                    .text_color(theme.muted_foreground)
                    .child(text),
            )
            .child(
                Button::new("basecamp-new-thread")
                    .outline()
                    .small()
                    .icon(crate::icons::Mark::NewThread)
                    .label(t!("palette-new-thread"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.workspace.update(cx, |ws, cx| ws.new_thread(cx))
                    })),
            )
            .into_any_element()
    }
}

impl Render for Basecamp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        #[cfg(any(test, feature = "test-support", feature = "shots"))]
        crate::test_support::rendered("Basecamp");
        let theme = cx.theme().clone();
        let review: Vec<Thread> = self
            .workspace
            .read(cx)
            .ready_for_review()
            .into_iter()
            .cloned()
            .collect();
        let unread = review.iter().any(Thread::is_unseen);
        let summary = self.shown().cloned();
        let activity: Vec<AnyElement> = match summary.as_deref() {
            Some(s) if !s.recap.is_empty() => {
                let mut out = vec![
                    self.totals(&s.recap, &s.spend, cx),
                    self.chart(&s.chart, window, cx),
                    self.table(
                        "basecamp-agent",
                        t!("settings-group-agents"),
                        t!("settings-general-agent"),
                        &s.agents,
                        &s.chart,
                        cx,
                    ),
                    self.table(
                        "basecamp-model",
                        t!("settings-page-models"),
                        t!("settings-general-model"),
                        &s.models,
                        &s.chart,
                        cx,
                    ),
                    self.table(
                        "basecamp-project",
                        t!("sidebar-projects"),
                        t!("settings-group-project"),
                        &s.projects,
                        &s.chart,
                        cx,
                    ),
                ];
                out.extend(self.machines(s, cx));
                out.push(self.top_threads(&s.insights, cx));
                out.push(self.work(&s.insights, cx));
                out.push(self.together(s, cx));
                out.push(self.plans(&s.insights, cx));
                out
            }
            Some(_) => vec![match self.load_error.clone() {
                Some(why) => self.load_failed(&why, cx),
                None => self.empty(cx),
            }],
            None => vec![
                div()
                    .text_size(px(text::BODY))
                    .text_color(theme.muted_foreground)
                    .child(t!("browser-extensions-loading"))
                    .into_any_element(),
            ],
        };
        let custom = matches!(self.range, Range::Custom { .. }).then(|| self.custom_days(cx));
        let live = self.live(cx);
        let drawer = self.picking.clone().map(|p| self.drawer(&p, cx));
        div()
            .id("basecamp")
            .test_support()
            .key_context("Basecamp")
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &Leave, _, cx| {
                if this.picking.is_some() {
                    return this.close_threads(cx);
                }
                this.workspace.update(cx, |ws, cx| ws.leave_basecamp(cx))
            }))
            .relative()
            .size_full()
            .font_features(FontFeatures(Arc::new(vec![("tnum".into(), 1)])))
            .child(
                div()
                    .id("basecamp-page")
                    .size_full()
                    .overflow_y_scroll()
                    .child(
                        v_flex()
                            .w_full()
                            .max_w(px(1040.))
                            .mx_auto()
                            .px(px(32.))
                            .pt(px(32.))
                            .pb(px(32.))
                            .gap(px(24.))
                            .child(self.header(unread, cx))
                            .children(custom)
                            .child(live)
                            .child(self.needs(&review, cx))
                            .children(activity),
                    ),
            )
            .children(drawer)
    }
}

/// A day span `n` days from `from`, local midnight to midnight (unix ms).
fn day_span(from: NaiveDate, n: usize) -> (i64, i64) {
    let tz = chrono::Local;
    (
        midnight(&tz, from),
        midnight(&tz, from + Days::days(n.max(1) as i64)),
    )
}

/// The figures at a drawer row's right edge: the thread's agent time and cost, and on the list
/// behind "Waited on you" what that list is about, how long it waited in all and its longest
/// wait ("4m · longest 2m").
pub fn picked_figures(pick: &Pick, t: &Picked) -> Vec<String> {
    if *pick == Pick::Waited {
        return vec![
            thread_waited(t.waited_ms),
            t!("basecamp-longest", time = thread_waited(t.longest_wait_ms)),
        ];
    }
    let mut figures = vec![];
    if t.agent_secs > 0 {
        figures.push(agent_time(t.agent_secs));
    }
    if t.usd > 0. {
        figures.push(crate::cost::usd(t.usd));
    }
    figures
}

/// `waited` on the list behind "Waited on you": a thread whose waits were all under a second is
/// still on it.
pub fn thread_waited(ms: i64) -> String {
    match ms {
        ..1000 => "<1s".to_string(),
        _ => waited(ms),
    }
}

/// How long an agent waited: "12s", "4m", "1h 5m".
pub fn waited(ms: i64) -> String {
    let secs = (ms / 1000).max(0) as u64;
    if secs < 60 {
        format!("{secs}s")
    } else {
        basecamp::duration(secs)
    }
}

/// A metric's total, as the chart's corner says it.
pub fn metric_value(metric: Metric, v: f64) -> String {
    match metric {
        Metric::AgentTime => agent_time(v as u64),
        Metric::Tokens => tokens_cell(v as u64),
        Metric::Cost => crate::cost::usd(v),
        Metric::Turns => t!("basecamp-count-turns", count = v as usize),
    }
}

/// A section's title, with a count beside it.
fn section_title(title: String, count: Option<usize>, cx: &App) -> AnyElement {
    h_flex()
        .pb(px(6.))
        .gap(px(6.))
        .text_size(px(text::TITLE))
        .child(div().font_semibold().child(title))
        .when_some(count.filter(|n| *n > 0), |el, n| {
            el.child(
                div()
                    .text_color(cx.theme().muted_foreground)
                    .child(n.to_string()),
            )
        })
        .into_any_element()
}

/// Rows between hairlines.
fn list(rows: Vec<AnyElement>, cx: &App) -> AnyElement {
    let line = cx.theme().foreground.opacity(0.07);
    v_flex()
        .border_t_1()
        .border_color(line)
        .children(
            rows.into_iter()
                .map(move |r| div().border_b_1().border_color(line).child(r)),
        )
        .into_any_element()
}

/// A row of "Needs you" or "Needs review", on one line: status icon, title, project, diff stat,
/// then what it waits for (or how long ago it finished). Clicking it opens the thread.
fn needs_row(
    t: &Thread,
    project: Option<String>,
    waiting: Option<Waiting>,
    now: i64,
    cx: &mut Context<Basecamp>,
) -> AnyElement {
    let theme = cx.theme().clone();
    // `key` names the status for tests (`review-paused-<id>`).
    let (key, icon, color, status): (&str, Icon, Hsla, Option<SharedString>) =
        match (t.run_state, waiting) {
            (RunState::NeedsYou, w) | (_, w @ Some(Waiting::SubAgent)) => {
                let w = w.unwrap_or(Waiting::Unknown);
                (
                    "needs",
                    w.icon(),
                    palette::needs_you(cx),
                    Some(w.label().shown().into_owned().into()),
                )
            }
            (RunState::Failed, _) => (
                "failed",
                Icon::new(IconName::CircleX),
                palette::red(cx),
                Some(t!("mark-failed").into()),
            ),
            (_, Some(Waiting::Checks)) => (
                "checks",
                Waiting::Checks.icon(),
                palette::red(cx),
                Some(Waiting::Checks.label().shown().into_owned().into()),
            ),
            // Stopped at a usage limit, to go on at its reset: not done, and no failure either.
            (RunState::Idle, _) if t.paused.is_some() => {
                let until = match t.paused.as_ref() {
                    Some(p) if p.offline => t!("basecamp-paused-offline"),
                    Some(p) => match p.resets_at {
                        Some(at) => t!(
                            "basecamp-paused-until",
                            time = crate::time::reset_clock(at, now).shown()
                        ),
                        None if p.cleared => t!("basecamp-paused-reset"),
                        None => t!("basecamp-paused"),
                    },
                    None => t!("basecamp-paused"),
                };
                (
                    "paused",
                    Icon::new(crate::assets::Lucide::Clock),
                    palette::caution(cx),
                    Some(until.into()),
                )
            }
            _ => (
                "done",
                Icon::new(IconName::CircleCheck),
                palette::emerald(cx),
                None,
            ),
        };
    let id = t.id.clone();
    // Ember as words is its darker ink, as in the sidebar.
    let words = if key == "needs" {
        palette::needs_you_text(cx)
    } else {
        color
    };
    h_flex()
        .id(SharedString::from(format!("review-{}", t.id)))
        .test_support()
        .h(px(34.))
        .gap(px(8.))
        .px(px(8.))
        .text_size(px(text::BODY))
        .cursor_pointer()
        .hover(|s| s.bg(theme.list_hover))
        .child(icon.size(px(14.)).text_color(color))
        .child(div().flex_1().min_w_0().truncate().child(t.title.clone()))
        .when_some(project, |el, p| {
            el.child(
                div()
                    .max_w(px(180.))
                    .flex_none()
                    .truncate()
                    .text_size(px(text::LABEL))
                    .text_color(theme.muted_foreground)
                    .child(p),
            )
        })
        .when(t.additions > 0 || t.deletions > 0, |el| {
            el.child(
                h_flex()
                    .flex_none()
                    .gap(px(4.))
                    .text_size(px(text::LABEL))
                    .child(
                        div()
                            .text_color(palette::emerald(cx))
                            .child(format!("+{}", t.additions)),
                    )
                    .child(
                        div()
                            .text_color(palette::red(cx))
                            .child(format!("−{}", t.deletions)),
                    ),
            )
        })
        .child(
            div()
                .id(SharedString::from(format!("review-{key}-{}", t.id)))
                .test_support()
                .flex_none()
                .min_w(px(36.))
                .text_right()
                .text_size(px(text::LABEL))
                .map(|el| match status {
                    Some(s) => el.font_medium().text_color(words).child(s),
                    None => el
                        .text_color(theme.muted_foreground)
                        .child(crate::time::relative(t.updated_at)),
                }),
        )
        .on_click(cx.listener(move |this, _, _, cx| {
            let id = id.clone();
            this.workspace
                .update(cx, |ws, cx| ws.navigate(Route::Thread(id), cx))
        }))
        .into_any_element()
}

/// "$1.28", "free" when it's known to have cost nothing, or "—" when none of it has a price.
pub fn cost(spend: &Spend) -> Said {
    if spend.priced() && spend.usd() == 0.0 {
        said!("cost-rate-free")
    } else if spend.priced() {
        crate::cost::usd(spend.usd()).into()
    } else {
        "—".into()
    }
}

/// "<1m", "42m", "1h 2m".
pub fn agent_time(secs: u64) -> String {
    if secs < 60 {
        "<1m".to_string()
    } else {
        basecamp::duration(secs)
    }
}

/// What Basecamp shows for a range, computed once per change (never per frame).
#[derive(Debug, Clone, PartialEq)]
pub struct Summary {
    /// The range's totals.
    pub recap: Recap,
    /// What the range cost: the tables' cost, all of it (reports that name no model priced as
    /// their thread's, which the recap's own total leaves unpriced).
    pub spend: Spend,
    /// Most tokens first.
    pub projects: Vec<Row>,
    /// Most tokens first.
    pub models: Vec<Row>,
    /// Most agent time first.
    pub agents: Vec<Row>,
    pub chart: Chart,
    /// How the work went, and how the user and the agents worked together.
    pub insights: Insights,
    /// Days in a row with work, as of now (whatever the range).
    pub streaks: Streaks,
}

/// A project's, a model's or an agent's part in a range.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub label: String,
    /// A model's or an agent's agent, for its logo.
    pub agent: Option<AgentId>,
    /// A model's id as reported (`None` with an agent: its default; for an agent's own row, too).
    pub model: Option<String>,
    /// A project's id (neither: threads in no project).
    pub project: Option<String>,
    /// The user's threads that worked in the range (sub-agents' work counts, not as threads).
    pub threads: usize,
    pub turns: usize,
    /// The part of those turns that ran in the range.
    pub agent_secs: u64,
    pub tokens: u64,
    pub spend: Spend,
    pub failed: usize,
}

impl Row {
    /// Its label as the page shows it: the row of threads in no project in the user's language.
    fn name(&self) -> Said {
        match (&self.agent, &self.project) {
            (None, None) => said!("sidebar-no-project"),
            _ => Said::from(&self.label),
        }
    }
}

/// The stretch each bar of the chart covers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Hour,
    Day,
    /// This many weeks from a Monday.
    Weeks(u32),
}

impl Step {
    /// "hour", "day", "week", "4 weeks".
    pub fn noun(self) -> Said {
        match self {
            Step::Hour => said!("basecamp-step-hour"),
            Step::Day => said!("basecamp-step-day"),
            Step::Weeks(1) => said!("basecamp-step-week"),
            Step::Weeks(n) => said!("basecamp-step-weeks", count = n),
        }
    }
}

/// One agent's part of a bar.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Segment {
    pub turns: usize,
    pub agent_secs: u64,
    pub tokens: u64,
    pub usd: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Bar {
    /// The stretch it covers: "2–3 PM", "Tue, Oct 7", "Week of Oct 6".
    pub label: Said,
    /// Where it starts and ends (unix ms; `end` exclusive).
    pub start: i64,
    pub end: i64,
    pub turns: usize,
    pub tokens: u64,
    /// Agent time spent in it, from the turns that overlap it.
    pub agent_secs: u64,
    /// What its reports cost at API prices.
    pub usd: f64,
    /// By agent, as `Chart::agents` orders them (the last, past `CHART_AGENTS`, the rest).
    pub segments: Vec<Segment>,
}

/// What the trend chart measures.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Metric {
    #[default]
    AgentTime,
    Tokens,
    Cost,
    Turns,
}

impl Metric {
    pub const ALL: [Metric; 4] = [
        Metric::AgentTime,
        Metric::Tokens,
        Metric::Cost,
        Metric::Turns,
    ];

    pub fn label(self) -> String {
        match self {
            Metric::AgentTime => t!("basecamp-agent-time"),
            Metric::Tokens => t!("basecamp-tokens"),
            Metric::Cost => t!("basecamp-api-cost"),
            Metric::Turns => t!("basecamp-turns"),
        }
    }
}

impl Segment {
    pub fn value(&self, m: Metric) -> f64 {
        match m {
            Metric::AgentTime => self.agent_secs as f64,
            Metric::Tokens => self.tokens as f64,
            Metric::Cost => self.usd,
            Metric::Turns => self.turns as f64,
        }
    }
}

impl Bar {
    pub fn value(&self, m: Metric) -> f64 {
        match m {
            Metric::AgentTime => self.agent_secs as f64,
            Metric::Tokens => self.tokens as f64,
            Metric::Cost => self.usd,
            Metric::Turns => self.turns as f64,
        }
    }

    /// What a phone says over it when it's touched: "2 PM–3 PM · 4 turns · 12K tokens".
    pub fn line(&self) -> String {
        let mut parts = vec![
            self.label.to_string(),
            basecamp::count(self.turns, "turn", "turns"),
        ];
        if self.tokens > 0 {
            parts.push(format!("{} tokens", fmt_tokens(self.tokens)));
        }
        parts.join(" · ")
    }

    /// The hovered line with every measure: "Tue, Oct 7 · 42m · 3 turns · 12K tokens · $0.40".
    pub fn detail(&self) -> String {
        let mut parts = vec![self.label.shown().into_owned()];
        if self.agent_secs > 0 {
            parts.push(agent_time(self.agent_secs));
        }
        parts.push(t!("basecamp-count-turns", count = self.turns));
        if self.tokens > 0 {
            parts.push(t!(
                "composer-switch-tokens",
                tokens = fmt_tokens(self.tokens)
            ));
        }
        if self.usd > 0. {
            parts.push(crate::cost::usd(self.usd));
        }
        parts.join(" · ")
    }
}

/// Agents drawn apart in the chart; the rest share one segment.
pub const CHART_AGENTS: usize = 5;

/// Turns, agent time, tokens and cost over the range: hours for a day, days for a week or a
/// month, days (weeks past three months) for all time, which spans at least a week, and for a
/// custom range.
#[derive(Debug, Clone, PartialEq)]
pub struct Chart {
    pub step: Step,
    pub bars: Vec<Bar>,
    /// Axis labels: the bar each sits under, and its text.
    pub ticks: Vec<(usize, Said)>,
    /// The agents its segments stand for, most agent time first (at most `CHART_AGENTS`; a
    /// segment more for the rest when there are more).
    pub agents: Vec<AgentId>,
    /// There's a segment for agents past `agents`.
    pub others: bool,
}

impl Chart {
    pub fn max(&self, m: Metric) -> f64 {
        self.bars.iter().map(|b| b.value(m)).fold(0., f64::max)
    }

    pub fn total(&self, m: Metric) -> f64 {
        self.bars.iter().map(|b| b.value(m)).sum()
    }

    /// What the chart draws when `m` is picked: agent time, unless no turn in the range was
    /// timed (turns of under a second, histories that don't say), then the turns.
    pub fn measured(&self, m: Metric) -> Metric {
        if m == Metric::AgentTime && self.total(m) == 0. && self.total(Metric::Turns) > 0. {
            Metric::Turns
        } else {
            m
        }
    }
}

/// All time is drawn a day a bar up to this many days, then a week (or several) a bar.
const CHART_DAYS: i64 = 91;
/// All time in at most this many bars of weeks.
const CHART_WEEKS: i64 = 104;

impl Summary {
    pub fn compute<Tz: TimeZone>(
        range: Range,
        now: &DateTime<Tz>,
        window: basecamp::Window,
        threads: &[ThreadActivity],
        streaks: Streaks,
    ) -> Summary {
        let recap = Recap::compute(window, now.timestamp_millis(), threads);
        let (projects, models, agents) = tables(&window, threads);
        let chart = chart(range, now, recap.first, threads);
        let insights = Insights::compute(&window, &now.timezone(), threads);
        let mut spend = Spend::default();
        for p in &projects {
            spend.merge(&p.spend);
        }
        Summary {
            recap,
            spend,
            projects,
            models,
            agents,
            chart,
            insights,
            streaks,
        }
    }
}

/// The ranges worked out in every pass, in the order they're offered.
const RANGES: [Range; 4] = Range::PRESETS;

/// Basecamp's numbers for every preset range at `now` (and `custom`, when one is picked), from
/// what was gathered: nothing is read.
pub fn summaries<Tz: TimeZone>(
    g: &basecamp::Gathered,
    now: &DateTime<Tz>,
    custom: Option<Range>,
) -> Vec<(Range, Summary)> {
    let streaks = insights::streaks(&g.threads, now);
    RANGES
        .into_iter()
        .chain(custom)
        .map(|range| (range, summary_with(g, range, now, streaks.clone())))
        .collect()
}

/// Basecamp's numbers for `range` at `now`, from what was gathered (the phone's, a range at a time).
pub fn summary<Tz: TimeZone>(g: &basecamp::Gathered, range: Range, now: &DateTime<Tz>) -> Summary {
    summary_with(g, range, now, insights::streaks(&g.threads, now))
}

fn summary_with<Tz: TimeZone>(
    g: &basecamp::Gathered,
    range: Range,
    now: &DateTime<Tz>,
    streaks: Streaks,
) -> Summary {
    let window = g.window(range, now);
    Summary::compute(range, now, window, g.threads_in(&window), streaks)
}

/// The tables by project, by model and by agent. A thread's turns, agent time and failures go to
/// its model (the one it was set to, else the one its reports name most) and its agent; its
/// tokens and their cost to the model and agent each report names (else the thread's). Every
/// column of each table adds up to the recap's total (threads aside, in the model and agent
/// tables: a thread that switched counts under each; cost aside, as the recap leaves reports that
/// name no model unpriced).
pub fn tables(
    window: &basecamp::Window,
    threads: &[ThreadActivity],
) -> (Vec<Row>, Vec<Row>, Vec<Row>) {
    struct Acc<'a> {
        row: Row,
        /// Reports, with the model each is priced as.
        usage: Vec<(&'a UsageRow, Option<&'a str>)>,
    }
    type Rows<'a> = Vec<(String, Acc<'a>)>;
    fn at<'a, 'b>(
        rows: &'b mut Rows<'a>,
        index: &mut HashMap<String, usize>,
        key: String,
        new: impl FnOnce() -> Row,
    ) -> &'b mut Acc<'a> {
        let i = *index.entry(key.clone()).or_insert_with(|| {
            rows.push((
                key,
                Acc {
                    row: new(),
                    usage: vec![],
                },
            ));
            rows.len() - 1
        });
        &mut rows[i].1
    }
    let blank = |label: String,
                 agent: Option<AgentId>,
                 model: Option<String>,
                 project: Option<String>| Row {
        label,
        agent,
        model,
        project,
        threads: 0,
        turns: 0,
        agent_secs: 0,
        tokens: 0,
        spend: Spend::default(),
        failed: 0,
    };
    let model_key = |agent: &AgentId, model: Option<&str>| {
        format!(
            "{}\u{0}{}",
            agent.key(),
            model.map(basecamp::model_key).unwrap_or_default()
        )
    };
    let (mut projects, mut models, mut agents): (Rows, Rows, Rows) = (vec![], vec![], vec![]);
    let (mut pi, mut mi, mut ai) = (HashMap::new(), HashMap::new(), HashMap::new());
    for t in threads {
        let usage: Vec<&UsageRow> = t.usage.iter().filter(|u| window.contains(u.at)).collect();
        let (mut prompts, mut turns, mut failed, mut secs) = (0, 0, 0, 0u64);
        for a in t.activity.iter().filter(|a| window.contains(a.at())) {
            match a {
                Activity::Prompt { .. } => prompts += 1,
                Activity::TurnEnd { at, took_secs }
                | Activity::TurnStopped { at, took_secs, .. } => {
                    turns += 1;
                    if let Activity::TurnStopped { failed: f, .. } = a {
                        failed += *f as usize;
                    }
                    let began = at - *took_secs as i64 * 1000;
                    secs += ((at.min(&window.end) - began.max(window.start)).max(0) / 1000) as u64;
                }
            }
        }
        // As the recap counts it: a thread with no record of its failed turns failed once.
        if failed == 0
            && t.thread.run_state == RunState::Failed
            && window.contains(t.thread.updated_at)
        {
            failed = 1;
        }
        let worked = prompts > 0 || turns > 0 || !usage.is_empty();
        if !worked && failed == 0 {
            continue;
        }
        // As the recap counts threads: sub-agents and editor chats aren't the user's threads.
        let own = (worked && t.thread.parent_id.is_none() && !t.thread.editor_chat) as usize;
        let tokens: u64 = usage.iter().map(|u| u.tokens.total()).sum();
        let model = t.thread.model.as_deref().or_else(|| busiest_model(&usage));
        // A report that names no model was the thread's.
        let named: Vec<(&UsageRow, Option<&str>)> = usage
            .iter()
            .map(|u| (*u, u.model.as_deref().or(model)))
            .collect();
        // By project.
        let (key, label, id) = match (&t.thread.project_id, &t.project) {
            (Some(id), Some(name)) => (id.clone(), name.clone(), Some(id.clone())),
            _ => (String::new(), "No project".to_string(), None),
        };
        let p = at(&mut projects, &mut pi, key, || blank(label, None, None, id));
        p.row.threads += own;
        p.row.turns += turns;
        p.row.agent_secs += secs;
        p.row.failed += failed;
        p.row.tokens += tokens;
        p.usage.extend(named.iter().copied());
        // By model, and by agent.
        let agent = &t.thread.agent;
        for (rows, index, key, new) in [
            (
                &mut models,
                &mut mi,
                model_key(agent, model),
                blank(
                    basecamp::model_label(agent, model),
                    Some(agent.clone()),
                    model.map(String::from),
                    None,
                ),
            ),
            (
                &mut agents,
                &mut ai,
                agent.key(),
                blank(agent.display_name(), Some(agent.clone()), None, None),
            ),
        ] {
            let r = at(rows, index, key, || new);
            r.row.threads += own;
            r.row.turns += turns;
            r.row.agent_secs += secs;
            r.row.failed += failed;
        }
        let mut counted = vec![model_key(agent, model)];
        let mut counted_agents = vec![agent.key()];
        for &(u, named) in &named {
            let key = model_key(&u.agent, named);
            let m = at(&mut models, &mut mi, key.clone(), || {
                blank(
                    basecamp::model_label(&u.agent, named),
                    Some(u.agent.clone()),
                    named.map(String::from),
                    None,
                )
            });
            m.row.tokens += u.tokens.total();
            m.usage.push((u, named));
            if !counted.contains(&key) {
                m.row.threads += own;
                counted.push(key);
            }
            let key = u.agent.key();
            let a = at(&mut agents, &mut ai, key.clone(), || {
                blank(u.agent.display_name(), Some(u.agent.clone()), None, None)
            });
            a.row.tokens += u.tokens.total();
            a.usage.push((u, named));
            if !counted_agents.contains(&key) {
                a.row.threads += own;
                counted_agents.push(key);
            }
        }
    }
    let finish = |rows: Vec<(String, Acc)>, by_time: bool| {
        let mut out: Vec<Row> = rows
            .into_iter()
            .map(|(_, a)| Row {
                spend: spend_of(&a.usage),
                ..a.row
            })
            .collect();
        out.sort_by(|a, b| {
            let first = if by_time {
                b.agent_secs
                    .cmp(&a.agent_secs)
                    .then(b.tokens.cmp(&a.tokens))
            } else {
                b.tokens.cmp(&a.tokens)
            };
            first
                .then(b.turns.cmp(&a.turns))
                .then(a.label.cmp(&b.label))
        });
        out
    };
    (
        finish(projects, false),
        finish(models, false),
        finish(agents, true),
    )
}

/// Reports, each with the model it's priced as.
type Priced<'a> = Vec<(&'a UsageRow, Option<&'a str>)>;

/// The model `usage` reports the most tokens for, if any report names one.
fn busiest_model<'a>(usage: &[&'a UsageRow]) -> Option<&'a str> {
    let mut by: Vec<(String, &'a str, u64)> = vec![];
    for u in usage {
        let Some(m) = u.model.as_deref() else {
            continue;
        };
        let key = basecamp::model_key(m);
        match by.iter_mut().find(|(k, ..)| *k == key) {
            Some((_, _, n)) => *n += u.tokens.total(),
            None => by.push((key, m, u.tokens.total())),
        }
    }
    by.into_iter().max_by_key(|(.., n)| *n).map(|(_, m, _)| m)
}

/// What `rows` cost, each priced as the model beside it, once per agent, model, UTC day and kind
/// of cost (as the recap prices them: report by report, a long history is slow).
fn spend_of(rows: &[(&UsageRow, Option<&str>)]) -> Spend {
    type Sum<'a> = (
        &'a AgentId,
        Option<&'a str>,
        i64,
        Option<bool>,
        TokenUsage,
        f64,
    );
    let mut index: HashMap<(&AgentId, Option<&str>, i64, Option<bool>), usize> = HashMap::new();
    let mut sums: Vec<Sum> = vec![];
    for (u, model) in rows {
        let key = (
            &u.agent,
            *model,
            u.at.div_euclid(86_400_000),
            u.cost.map(|c| c.reported),
        );
        let i = *index.entry(key).or_insert_with(|| {
            sums.push((key.0, key.1, u.at, key.3, TokenUsage::default(), 0.));
            sums.len() - 1
        });
        sums[i].4.add(&u.tokens);
        sums[i].5 += u.cost.map_or(0., |c| c.usd);
    }
    let mut spend = Spend::default();
    for (agent, model, at, reported, tokens, usd) in &sums {
        spend.add(
            agent,
            *model,
            tokens,
            reported.map(|reported| UsageCost {
                usd: *usd,
                reported,
            }),
            *at,
        );
    }
    spend
}

/// The first instant of `day` in `tz` (where a clock change skips midnight, the next hour).
fn midnight<Tz: TimeZone>(tz: &Tz, day: NaiveDate) -> i64 {
    let at = day.and_hms_opt(0, 0, 0).expect("midnight");
    (0..3)
        .find_map(|h| tz.from_local_datetime(&(at + Days::hours(h))).earliest())
        .map(|d| d.timestamp_millis())
        .unwrap_or_else(|| at.and_utc().timestamp_millis())
}

/// The chart of `range` at `now` (in `now`'s time zone). `first`: the earliest activity, where
/// all time starts (at least a week back, so it's never a single day).
pub fn chart<Tz: TimeZone>(
    range: Range,
    now: &DateTime<Tz>,
    first: Option<i64>,
    threads: &[ThreadActivity],
) -> Chart {
    let tz = now.timezone();
    let today = now.date_naive();
    let monday = |d: NaiveDate| d - Days::days(d.weekday().num_days_from_monday() as i64);
    let days_or_weeks = |first: NaiveDate, last: NaiveDate| match (last - first).num_days() + 1 {
        days @ ..=CHART_DAYS => (first, Step::Day, days),
        _ => {
            let from = monday(first);
            let weeks = (last - from).num_days() / 7 + 1;
            let per = (weeks + CHART_WEEKS - 1) / CHART_WEEKS;
            (from, Step::Weeks(per as u32), (weeks + per - 1) / per)
        }
    };
    let (start, step, n) = match range {
        Range::Today => (today, Step::Hour, 24),
        Range::Week => (monday(today), Step::Day, 7),
        Range::Month => {
            let first = today.with_day(1).unwrap_or(today);
            let next = first
                .checked_add_months(chrono::Months::new(1))
                .unwrap_or(first + Days::days(31));
            (first, Step::Day, (next - first).num_days())
        }
        Range::All => {
            let first = first
                .and_then(|f| tz.timestamp_millis_opt(f).single())
                .map(|d| d.date_naive())
                .filter(|d| *d < today)
                .unwrap_or(today);
            days_or_weeks(first.min(today - Days::days(6)), today)
        }
        Range::Custom { .. } => {
            let (a, b) = range.days().unwrap_or((today, today));
            if a == b {
                (a, Step::Hour, 24)
            } else {
                days_or_weeks(a, b)
            }
        }
    };
    let n = n.max(1) as usize;
    let day_of = |i: usize| match step {
        Step::Hour => start,
        Step::Day => start + Days::days(i as i64),
        Step::Weeks(per) => start + Days::days(i as i64 * 7 * per as i64),
    };
    // Where each bar starts, and where the last ends.
    let bounds: Vec<i64> = (0..=n)
        .map(|i| match step {
            Step::Hour => midnight(&tz, start) + i as i64 * 3_600_000,
            _ => midnight(&tz, day_of(i)),
        })
        .collect();
    let bar_of = |ms: i64| -> Option<usize> {
        if ms < bounds[0] || ms >= bounds[n] {
            return None;
        }
        Some(bounds.partition_point(|b| *b <= ms) - 1).filter(|i| *i < n)
    };
    let this_year = |d: NaiveDate| d.year() == today.year();
    let short = |d: NaiveDate| {
        let month = crate::time::month(d.month());
        said!("time-short-date", month = month, day = d.day())
    };
    let date = |d: NaiveDate| {
        if this_year(d) {
            short(d)
        } else {
            let month = crate::time::month(d.month());
            said!("time-day", month = month, day = d.day(), year = d.year())
        }
    };
    // The agents drawn apart: most agent time first, then most tokens.
    let mut weight: HashMap<AgentId, (u64, u64)> = HashMap::new();
    for t in threads {
        for a in &t.activity {
            if let Activity::TurnEnd { at, took_secs } | Activity::TurnStopped { at, took_secs, .. } =
                *a
                && bar_of(at).is_some()
            {
                weight.entry(t.thread.agent.clone()).or_default().0 += took_secs as u64;
            }
        }
        for u in &t.usage {
            if bar_of(u.at).is_some() {
                weight.entry(u.agent.clone()).or_default().1 += u.tokens.total();
            }
        }
    }
    let mut ranked: Vec<(AgentId, (u64, u64))> = weight.into_iter().collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.key().cmp(&b.0.key())));
    let others = ranked.len() > CHART_AGENTS;
    let agents: Vec<AgentId> = ranked
        .into_iter()
        .take(CHART_AGENTS)
        .map(|(a, _)| a)
        .collect();
    let slots = agents.len() + others as usize;
    let slot = |a: &AgentId| agents.iter().position(|x| x == a).unwrap_or(CHART_AGENTS);
    let mut bars: Vec<Bar> = (0..n)
        .map(|i| {
            let label = match step {
                Step::Hour => hour_name(i as u32).and("–", hour_name(i as u32 + 1)),
                Step::Day => said!(
                    "basecamp-weekday-date",
                    weekday = weekday(day_of(i)),
                    date = date(day_of(i))
                ),
                Step::Weeks(1) => said!("basecamp-week-of", date = date(day_of(i))),
                Step::Weeks(per) => {
                    date(day_of(i)).and(" – ", date(day_of(i) + Days::days(7 * per as i64 - 1)))
                }
            };
            Bar {
                label,
                start: bounds[i],
                end: bounds[i + 1],
                turns: 0,
                tokens: 0,
                agent_secs: 0,
                usd: 0.,
                segments: vec![Segment::default(); slots],
            }
        })
        .collect();
    let seg = |bars: &mut Vec<Bar>, i: usize, a: &AgentId| -> usize {
        slot(a).min(bars[i].segments.len().saturating_sub(1))
    };
    // Reports by bar and agent slot, priced together.
    let mut priced: HashMap<(usize, usize), Priced> = HashMap::new();
    for t in threads {
        for a in &t.activity {
            if let Activity::TurnEnd { at, took_secs }
            | Activity::TurnStopped { at, took_secs, .. } = *a
            {
                if let Some(i) = bar_of(at) {
                    bars[i].turns += 1;
                    let k = seg(&mut bars, i, &t.thread.agent);
                    bars[i].segments[k].turns += 1;
                }
                // Its time, spread over the bars it ran in.
                let began = at - took_secs as i64 * 1000;
                let (from, to) = (began.max(bounds[0]), at.min(bounds[n]));
                if to > from
                    && let (Some(f), Some(l)) = (bar_of(from), bar_of(to - 1))
                {
                    for i in f..=l {
                        let overlap = (to.min(bounds[i + 1]) - from.max(bounds[i])).max(0) / 1000;
                        bars[i].agent_secs += overlap as u64;
                        let k = seg(&mut bars, i, &t.thread.agent);
                        bars[i].segments[k].agent_secs += overlap as u64;
                    }
                }
            }
        }
        for u in &t.usage {
            if let Some(i) = bar_of(u.at) {
                bars[i].tokens += u.tokens.total();
                let k = seg(&mut bars, i, &u.agent);
                bars[i].segments[k].tokens += u.tokens.total();
                priced
                    .entry((i, k))
                    .or_default()
                    .push((u, u.model.as_deref().or(t.thread.model.as_deref())));
            }
        }
    }
    for ((i, k), rows) in priced {
        let usd = spend_of(&rows).usd();
        bars[i].usd += usd;
        bars[i].segments[k].usd += usd;
    }
    let ticks: Vec<(usize, Said)> = match step {
        Step::Hour => vec![
            (0, hour_name(0)),
            (6, hour_name(6)),
            (12, said!("basecamp-noon")),
            (18, hour_name(18)),
        ],
        Step::Day if range == Range::Week => (0..n).map(|i| (i, weekday(day_of(i)))).collect(),
        _ => {
            // A date under every bar while there's room, else six spread across.
            let label = |i: usize| {
                let d = day_of(i);
                if this_year(d) || step == Step::Day {
                    short(d)
                } else {
                    said!(
                        "basecamp-month-year",
                        month = crate::time::month(d.month()),
                        year = d.year()
                    )
                }
            };
            let at: Vec<usize> = if n <= 8 {
                (0..n).collect()
            } else {
                (0..6).map(|k| (k * (n - 1) + 2) / 5).collect()
            };
            let mut out: Vec<(usize, Said)> = vec![];
            for i in at {
                if out.last().is_none_or(|(j, l)| *j != i && *l != label(i)) {
                    out.push((i, label(i)));
                }
            }
            out
        }
    };
    Chart {
        step,
        bars,
        ticks,
        agents,
        others,
    }
}

/// "12 AM", "2 PM" for an hour of the day (24 is midnight again).
fn hour_name(h: u32) -> Said {
    said!("basecamp-hour", hour = h % 24)
}

/// "Tue".
fn weekday(day: NaiveDate) -> Said {
    said!("time-weekday", weekday = day.weekday().number_from_monday())
}

/// What a figure over a range is called: "Turns this week".
fn over(figure: Said, when: &Said) -> Said {
    said!("basecamp-figure-when", figure = figure, when = when)
}

/// A kind of tool call, as the page lists them.
fn tool_name(kind: ToolKind) -> Said {
    match kind {
        ToolKind::Command => said!("basecamp-tool-commands"),
        ToolKind::Edit => said!("basecamp-tool-edits"),
        ToolKind::Read => said!("basecamp-tool-reads"),
        ToolKind::Search => said!("basecamp-tool-searches"),
        ToolKind::Web => said!("basecamp-tool-web"),
        ToolKind::Agent => said!("settings-subagents"),
        ToolKind::PullRequest => said!("settings-project-pull-requests"),
        ToolKind::Other => said!("basecamp-tool-other"),
    }
}

// Phones from before `basecamp_v2` (`remote/basecamp.rs`) draw the recap as tiles and a profile,
// worded here as the Mac's Basecamp once did.

/// What a stat tile shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TileKind {
    BestModel,
    WorkedMostOn,
    Tokens,
    /// Agent time, with failed turns in its note.
    AgentTime,
    PlanLeft,
}

/// A tile's words, and what's drawn beside its figure: Basecamp's and the phone's.
#[derive(Debug, Clone)]
pub struct TileData {
    pub kind: TileKind,
    pub label: String,
    pub figure: String,
    pub note: String,
    /// The logo beside the figure.
    pub agent: Option<AgentId>,
    /// The project badge beside it (id, name).
    pub project: Option<(String, String)>,
    /// How much of a plan is left, 0–100.
    pub left: Option<f32>,
    pub resets_at: Option<i64>,
}

/// The tiles under the profile, in order: the best model, the project worked on most, the
/// tokens, the agents' time, then what's left of each plan that reports limits.
pub fn tile_data(recap: &Recap, ws: &Workspace) -> Vec<TileData> {
    let mut tiles = vec![];
    let tile = |kind, label: &str, figure: String, note: String| TileData {
        kind,
        label: label.to_string(),
        figure,
        note,
        agent: None,
        project: None,
        left: None,
        resets_at: None,
    };
    if let Some(best) = recap.best_model() {
        let reported = if recap.tokens_complete() {
            ""
        } else {
            "reported "
        };
        let note = match recap.token_share(best) {
            Some(100) => format!(
                "All the {reported}tokens · {}",
                basecamp::count(best.turns, "turn", "turns")
            ),
            Some(share) => format!(
                "{share}% of {reported}tokens · {}",
                basecamp::count(best.turns, "turn", "turns")
            ),
            None if best.turns == recap.turns => format!("Every turn ({})", recap.turns),
            None => format!("{} of {} turns", best.turns, recap.turns),
        };
        tiles.push(TileData {
            agent: Some(best.agent.clone()),
            ..tile(
                TileKind::BestModel,
                "Your best model",
                basecamp::model_label(&best.agent, best.model.as_deref()),
                note,
            )
        });
    }
    if let Some(top) = recap.projects.first() {
        let mut note = basecamp::count(top.prompts, "prompt", "prompts");
        if top.tokens > 0 {
            note.push_str(&format!(" · {} tokens", fmt_tokens(top.tokens)));
        }
        tiles.push(TileData {
            project: Some((top.id.clone(), top.name.clone())),
            ..tile(
                TileKind::WorkedMostOn,
                "You worked most on",
                top.name.clone(),
                note,
            )
        });
    }
    let total = recap.tokens.total();
    if total > 0 {
        tiles.push(tile(
            TileKind::Tokens,
            "You used",
            format!("{} tokens", fmt_tokens(total)),
            tokens_note(recap, during(recap.window.range)).to_string(),
        ));
    }
    if recap.agent_secs > 0 || recap.failed > 0 {
        // Said of the range, so a failure from before it still waiting for review (on the
        // left) doesn't contradict it.
        let when = during(recap.window.range);
        let note = match recap.failed {
            0 => format!("Nothing failed {when}"),
            n => format!("{} failed {when}", basecamp::count(n, "turn", "turns")),
        };
        tiles.push(tile(
            TileKind::AgentTime,
            "Your agents worked for",
            basecamp::duration(recap.agent_secs),
            note,
        ));
    }
    // Plan limits, for each agent on the Usage card that reports them: the one closest to running out.
    let shown: Vec<String> = ws.usage_shown().iter().map(AgentId::key).collect();
    let mut agents: Vec<(&String, &trek_agents::AgentStatus)> = ws
        .agent_status
        .iter()
        .filter(|(k, s)| !s.limits.is_empty() && shown.contains(k))
        .collect();
    agents.sort_by_key(|(k, _)| k.as_str());
    for (key, status) in agents {
        let Some(limit) = status
            .limits
            .iter()
            .max_by(|a, b| a.percent.total_cmp(&b.percent))
        else {
            continue;
        };
        let agent = AgentId::from_key(key);
        let left = crate::limit_bar::remaining(limit.percent);
        let label = format!(
            "Left on {}",
            status.plan.clone().unwrap_or_else(|| agent.display_name())
        );
        let resets = limit
            .resets_at
            .map(crate::time::until)
            .map(|u| format!(" · resets {u}"))
            .unwrap_or_default();
        tiles.push(TileData {
            agent: Some(agent),
            left: Some(left),
            resets_at: limit.resets_at,
            ..tile(
                TileKind::PlanLeft,
                &label,
                format!("{left:.0}%"),
                format!("{}{resets}", limit.label),
            )
        });
    }
    tiles
}

/// The line beside "Basecamp": a greeting with the date, or for all time, since when.
pub fn greeting_line(range: Range, recap: Option<&Recap>) -> String {
    let now = chrono::Local::now();
    let hello = basecamp::greeting(chrono::Timelike::hour(&now));
    let since = recap
        .filter(|r| r.window.range == Range::All && range == Range::All)
        .and_then(|r| r.first)
        .map(local);
    match since {
        Some(d) if d.year() == now.year() => {
            format!("{hello} — on the trail since {}", d.format("%-d %B"))
        }
        Some(d) => format!("{hello} — on the trail since {}", d.format("%-d %B %Y")),
        None => format!("{hello}, {}", now.format("%A %-d %B")),
    }
}

/// "Today's trek", "This week's trek", "Your trek so far".
pub fn trek_title(range: Range) -> &'static str {
    match range {
        Range::Today => "Today's trek",
        Range::Week => "This week's trek",
        Range::Month => "This month's trek",
        Range::All => "Your trek so far",
        Range::Custom { .. } => "Your trek on these days",
    }
}

/// What the empty recap invites to.
pub fn invitation(range: Range) -> String {
    match range {
        Range::All => "Nothing on the trail yet — start a thread.".to_string(),
        range => format!(
            "Nothing on the trail yet {} — start a thread.",
            during(range)
        ),
    }
}

/// What a thread that needs the user is waiting for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Waiting {
    Approval,
    Question,
    Plan,
    /// A secret the agent asked for, as its card names it (a question in form, not in words).
    Secret,
    /// The request went with its session (Trek was relaunched): it's asked again on reopening.
    Unknown,
    /// A sub-agent of the thread's waits on an approval: its row in the thread opens it.
    SubAgent,
    /// A pull request it opened is failing (`Workspace::checks_failing`).
    Checks,
}

impl Waiting {
    pub fn of(request: Option<&crate::workspace::PendingPermission>) -> Waiting {
        match request.map(|r| &r.prompt) {
            Some(Some(trek_agents::Prompt::Questions(_) | trek_agents::Prompt::Server(_))) => {
                Waiting::Question
            }
            Some(Some(trek_agents::Prompt::Plan(_))) => Waiting::Plan,
            Some(Some(trek_agents::Prompt::Secret { .. })) => Waiting::Secret,
            Some(None) => Waiting::Approval,
            None => Waiting::Unknown,
        }
    }

    pub fn label(self) -> Said {
        match self {
            Waiting::Approval => said!("basecamp-waiting-approval"),
            Waiting::Question => said!("tool-question"),
            Waiting::Plan => said!("composer-awaiting-plan"),
            Waiting::Secret => said!("basecamp-waiting-secret"),
            Waiting::Unknown => said!("mark-needs-you"),
            Waiting::SubAgent => said!("waiting-sub-agent"),
            Waiting::Checks => said!("composer-checks-failed"),
        }
    }

    fn icon(self) -> Icon {
        match self {
            Waiting::Approval => Icon::new(crate::assets::Lucide::ShieldCheck),
            Waiting::Question => Icon::new(crate::assets::Lucide::MessageSquare),
            Waiting::Plan => Icon::new(crate::assets::Lucide::ListChecks),
            Waiting::Secret => Icon::new(crate::assets::Lucide::ShieldCheck),
            Waiting::Unknown => Icon::new(IconName::CircleAlert),
            Waiting::SubAgent => Icon::new(crate::assets::Lucide::ShieldCheck),
            Waiting::Checks => Icon::new(IconName::CircleX),
        }
    }
}

/// The line over the profile: the hovered stretch's numbers, else where the summit was.
pub fn profile_line(recap: &Recap, hovered: Option<usize>) -> String {
    match hovered.and_then(|i| recap.buckets.get(i).map(|b| (i, b))) {
        Some((i, b)) => {
            let mut parts = vec![stretch_label(recap, i)];
            if b.prompts > 0 {
                parts.push(basecamp::count(b.prompts, "prompt", "prompts"));
            }
            if b.agent_secs > 0 {
                parts.push(format!(
                    "{} of agent time",
                    basecamp::duration(b.agent_secs)
                ));
            }
            if b.tokens > 0 {
                parts.push(format!("{} tokens", fmt_tokens(b.tokens)));
            }
            if parts.len() == 1 {
                parts.push("quiet".into());
            }
            parts.join(" · ")
        }
        None => match recap.peak() {
            Some(i) => format!("Peak {}", summit_label(recap, i)),
            None => "No activity yet".into(),
        },
    }
}

const HOUR: i64 = 3_600_000;
const DAY: i64 = 24 * HOUR;

/// The range as a sentence ends with it: "Nothing failed today", "… so far".
pub fn during(range: Range) -> Said {
    match range {
        Range::Today => said!("basecamp-during-today"),
        Range::Week => said!("basecamp-during-week"),
        Range::Month => said!("basecamp-during-month"),
        Range::All => said!("basecamp-during-all"),
        Range::Custom { .. } => said!("basecamp-during-custom"),
    }
}

fn local(ms: i64) -> chrono::DateTime<chrono::Local> {
    chrono::DateTime::from_timestamp_millis(ms)
        .unwrap_or_default()
        .with_timezone(&chrono::Local)
}

/// The local hour of `ms`: "2 PM".
fn hour(ms: i64) -> String {
    local(ms).format("%-I %p").to_string()
}

/// The day a stretch of days or weeks starts on: "Sep 14", with the year when it isn't this
/// one. Read at its noon, as across a clock change it may start an hour either side of midnight.
fn day(start: i64) -> String {
    let d = local(start + DAY / 2);
    if d.year() == chrono::Local::now().year() {
        d.format("%b %-d").to_string()
    } else {
        d.format("%b %-d, %Y").to_string()
    }
}

/// A stretch of the profile, for the line above it: "2–3 PM", "Tue 3–6 PM", "Sep 14", "week of
/// Sep 8", "Sep 8 – Oct 5".
pub fn stretch_label(recap: &Recap, i: usize) -> String {
    let w = &recap.window;
    let start = w.start + i as i64 * w.bucket_ms;
    if w.bucket_ms >= 2 * 7 * DAY {
        return format!("{} – {}", day(start), day(start + w.bucket_ms - DAY));
    }
    if w.bucket_ms >= 7 * DAY {
        return format!("week of {}", day(start));
    }
    if w.bucket_ms >= DAY {
        return day(start);
    }
    let (a, b) = (hour(start), hour(start + w.bucket_ms));
    let span = match (a.split_once(' '), b.split_once(' ')) {
        (Some((h0, m0)), Some((h1, m1))) if m0 == m1 => format!("{h0}–{h1} {m1}"),
        _ => format!("{a}–{b}"),
    };
    // Over more than a day, which day.
    if w.end - w.start > DAY + HOUR {
        format!("{} {span}", local(start).format("%a"))
    } else {
        span
    }
}

/// Where the summit was: "at 2 PM", "on Tuesday", "on Sep 14", "the week of Sep 8".
pub fn summit_label(recap: &Recap, i: usize) -> String {
    let w = &recap.window;
    let start = w.start + i as i64 * w.bucket_ms;
    if w.bucket_ms >= 2 * 7 * DAY {
        format!("in the weeks from {}", day(start))
    } else if w.bucket_ms >= 7 * DAY {
        format!("the week of {}", day(start))
    } else if w.bucket_ms >= DAY {
        format!("on {}", day(start))
    } else if w.end - w.start > DAY + HOUR {
        format!("on {}", local(start).format("%A"))
    } else {
        format!("at {}", hour(start))
    }
}

/// The profile's axis labels, as fractions of its width: the hours of a day, the days of a few,
/// else five dates spread across it ("Sep 14", or "Sep 2025" when it reaches back past this year).
pub fn ticks(w: &basecamp::Window) -> Vec<(f32, String)> {
    ticks_at(w, chrono::Local::now())
}

fn ticks_at(w: &basecamp::Window, now: chrono::DateTime<chrono::Local>) -> Vec<(f32, String)> {
    let span = (w.end - w.start).max(1) as f32;
    if w.bucket_ms < 3 * HOUR {
        return [(6, "6 AM"), (12, "Noon"), (18, "6 PM")]
            .iter()
            .map(|(h, l)| ((*h as f32 * HOUR as f32) / span, l.to_string()))
            .collect();
    }
    if w.bucket_ms < DAY {
        let days = ((w.end - w.start + DAY / 2) / DAY).max(1);
        return (0..days)
            .map(|d| {
                (
                    (d as f32 + 0.5) / days as f32,
                    local(w.start + d * DAY + DAY / 2).format("%a").to_string(),
                )
            })
            .collect();
    }
    let n = w.buckets();
    // The year, for weeks that began in an earlier one, or a stretch that was over by then: a few
    // weeks up to today say their days, in January too.
    let long = w.bucket_ms >= 7 * DAY;
    let from = if long { w.start + DAY / 2 } else { w.end - 1 };
    let years = local(from.min(now.timestamp_millis())).year() != now.year();
    let mut out: Vec<(f32, String)> = vec![];
    for f in [0.1, 0.3, 0.5, 0.7, 0.9] {
        let i = ((f * n as f32) as usize).min(n - 1);
        let d = local(w.start + i as i64 * w.bucket_ms + DAY / 2);
        let label = if years {
            d.format("%b %Y")
        } else {
            d.format("%b %-d")
        }
        .to_string();
        if out.last().is_none_or(|(_, l)| *l != label) {
            out.push(((i as f32 + 0.5) / n as f32, label));
        }
    }
    out
}

/// A token count for a table cell or a tile: a dash when nothing was reported, which isn't the
/// same as none used.
pub fn tokens_cell(tokens: u64) -> String {
    if tokens == 0 {
        "—".to_string()
    } else {
        fmt_tokens(tokens)
    }
}

/// What the tokens tile says under its figure: what they'd cost at API prices (as far as they
/// have a price, saying how many haven't), then where they came from. Kept short, as the tile is
/// narrow and a caveat saying the total is incomplete has to stay in view: with one, the span
/// goes (the header's range already names it).
/// How many reasons a thread on the failures list shows.
const REASONS_SHOWN: usize = 3;

/// The line under the tokens tile, which sits beside the API cost tile: how much of the work
/// the figure covers, or how much of it came from cache; never the cost again.
pub fn tokens_tile_note(recap: &basecamp::Recap) -> String {
    if recap.tokens_partial() {
        return t!(
            "basecamp-tokens-partial",
            reported = recap.threads_with_tokens,
            threads = recap.threads
        );
    }
    if recap.tokens.cache_read > 0 {
        return t!(
            "basecamp-tokens-from-cache",
            tokens = fmt_tokens(recap.tokens.cache_read)
        );
    }
    t!("basecamp-tokens-reported")
}

/// The line under the failures tile: what share of the turns failed ("1.7% of turns").
pub fn failure_rate(recap: &basecamp::Recap) -> Option<String> {
    if recap.turns == 0 {
        return None;
    }
    let pct = recap.failed as f64 * 100. / recap.turns as f64;
    Some(if recap.failed == 0 {
        t!("basecamp-failure-rate", percent = 0)
    } else if pct < 0.1 {
        t!("basecamp-failure-rate-under")
    } else if pct >= 10. {
        t!("basecamp-failure-rate", percent = format!("{pct:.0}"))
    } else {
        t!("basecamp-failure-rate", percent = format!("{pct:.1}"))
    })
}

/// What the tokens cost at API prices in the range `when` names, and what that leaves out; with
/// no price, where they came from.
pub fn tokens_note(recap: &basecamp::Recap, when: impl Into<Said>) -> Said {
    let (reported, threads) = (recap.threads_with_tokens, recap.threads);
    let partial = recap.tokens_partial();
    if recap.spend.usd() == 0.0 {
        return if partial {
            said!(
                "basecamp-tokens-partial",
                reported = reported,
                threads = threads
            )
        } else if recap.tokens.cache_read > 0 {
            said!(
                "basecamp-tokens-read-from-cache",
                tokens = fmt_tokens(recap.tokens.cache_read)
            )
        } else {
            said!("basecamp-tokens-reported")
        };
    }
    let cost = said!(
        "cost-at-api-prices",
        cost = crate::cost::usd(recap.spend.usd())
    );
    let unpriced = (recap.spend.unpriced() > 0).then(|| {
        said!(
            "basecamp-tokens-unpriced",
            tokens = fmt_tokens(recap.spend.unpriced())
        )
    });
    let partial = partial.then(|| {
        said!(
            "basecamp-tokens-threads",
            reported = reported,
            threads = threads
        )
    });
    let caveats: Vec<Said> = [unpriced, partial].into_iter().flatten().collect();
    if caveats.is_empty() {
        return cost.and(" ", when);
    }
    caveats
        .into_iter()
        .fold(cost, |note, caveat| note.and(" · ", caveat))
}

#[cfg(test)]
mod tests {
    use super::{DAY, failure_rate, stretch_label, summit_label, ticks, ticks_at, tokens_note};
    use chrono::TimeZone as _;
    use trek_core::basecamp::{Range, Recap, ThreadActivity};
    use trek_core::store::{Activity, Store, UsageRow};
    use trek_core::{AgentId, Effort, HandHolding, TokenUsage, UsageCost};

    #[test]
    fn the_tokens_tile_says_what_they_cost_at_api_prices() {
        let window = Range::Today.window(&chrono::Local::now());
        let at = window.start + 60_000;
        let s = Store::in_memory().unwrap();
        let thread = |agent: AgentId| {
            let t = s
                .create_thread(None, agent, None, Effort::High, HandHolding::Auto)
                .unwrap();
            ThreadActivity {
                thread: t,
                project: None,
                activity: vec![
                    Activity::Prompt { at },
                    Activity::TurnEnd {
                        at: at + 1_000,
                        took_secs: 1,
                    },
                ],
                usage: vec![],
                tools: vec![],
                waits: vec![],
            }
        };
        let row = |t: &ThreadActivity, model: &str, tokens: TokenUsage, cost: Option<UsageCost>| {
            UsageRow {
                thread_id: t.thread.id.clone(),
                at,
                agent: t.thread.agent.clone(),
                model: Some(model.into()),
                tokens,
                cost,
            }
        };
        let mut claude = thread(AgentId::ClaudeCode);
        claude.usage = vec![row(
            &claude,
            "claude-opus-5-5",
            TokenUsage {
                input: 10,
                output: 400,
                cache_read: 30_000,
                cache_write: 2_000,
            },
            Some(UsageCost::reported(1.25)),
        )];
        // Recorded before Trek kept costs: priced now, 100,000 × $0.20 + 10,000 × $1.20 per million.
        let mut codex = thread(AgentId::Codex);
        codex.usage = vec![row(
            &codex,
            "gpt-5.6-luna",
            TokenUsage {
                input: 100_000,
                output: 10_000,
                ..Default::default()
            },
            None,
        )];
        let r = Recap::compute(window, at + 5_000, &[claude.clone(), codex]);
        assert_eq!(tokens_note(&r, "today"), "≈ $1.28 at API prices today");
        // The tile's own line leaves the cost to the API cost tile beside it.
        let line = super::tokens_tile_note(&r);
        assert!(
            line.ends_with(" from cache") && !line.contains('$'),
            "{line}"
        );
        assert_eq!(
            tokens_note(&r, super::during(Range::All)),
            "≈ $1.28 at API prices so far"
        );
        // Threads that didn't report their tokens are said to be missing from it.
        let quiet = thread(AgentId::Acp("kimi".into()));
        let r = Recap::compute(window, at + 5_000, &[claude.clone(), quiet]);
        assert_eq!(
            tokens_note(&r, "this week"),
            "≈ $1.25 at API prices · 1 of 2 threads"
        );
        // Tokens on a model without a known price are said to be left out.
        let mut fusion = thread(AgentId::Acp("devin".into()));
        fusion.usage = vec![row(
            &fusion,
            "fusion-x",
            TokenUsage {
                input: 2_000_000,
                output: 5_000,
                ..Default::default()
            },
            None,
        )];
        let r = Recap::compute(window, at + 5_000, &[claude.clone(), fusion.clone()]);
        assert_eq!(
            tokens_note(&r, "today"),
            "≈ $1.25 at API prices · 2M tokens unpriced"
        );
        let r = Recap::compute(
            window,
            at + 5_000,
            &[
                claude.clone(),
                fusion.clone(),
                thread(AgentId::Acp("kimi".into())),
            ],
        );
        assert_eq!(
            tokens_note(&r, "today"),
            "≈ $1.25 at API prices · 2M tokens unpriced · 2 of 3 threads"
        );
        // Nothing priced: just where the tokens came from.
        let r = Recap::compute(
            window,
            at + 5_000,
            &[fusion, thread(AgentId::Acp("kimi".into()))],
        );
        assert_eq!(tokens_note(&r, "today"), "From 1 of 2 threads");
        assert_eq!(super::cost(&r.spend), "—");
        // A free model's: free, and no "$0.00".
        let mut free = thread(AgentId::OpenCode);
        free.usage = vec![row(
            &free,
            "opencode/hy4-flash-free",
            TokenUsage {
                input: 2_000,
                ..Default::default()
            },
            Some(trek_core::UsageCost::reported(0.0)),
        )];
        let r = Recap::compute(window, at + 5_000, &[free]);
        assert_eq!(super::cost(&r.spend), "free");
        assert_eq!(tokens_note(&r, "today"), "As your agents reported them");
    }

    #[test]
    fn a_few_weeks_say_their_days_in_january_too() {
        for (year, month, day) in [(2027, 1, 1), (2027, 1, 20), (2026, 7, 15)] {
            let now = chrono::Local
                .with_ymd_and_hms(year, month, day, 12, 0, 0)
                .unwrap();
            let all = |days: i64| {
                let first = now - chrono::Duration::days(days);
                let w = Range::All.window_from(&now, Some(first.timestamp_millis()));
                ticks_at(&w, now)
            };
            // Six weeks: a day each, without the year, though some were in the last one.
            let weeks = all(41);
            assert_eq!(weeks.len(), 5, "{weeks:?}");
            assert!(weeks.iter().all(|(_, l)| !l.contains("202")), "{weeks:?}");
            // Over a year: the year with each.
            let year = all(400);
            assert!(year.iter().all(|(_, l)| l.contains(" 202")), "{year:?}");
        }
    }

    #[test]
    fn all_time_is_labelled_by_the_hour_day_or_week_it_is_drawn_in() {
        let now = chrono::Local::now();
        let ago = |days: i64| now - chrono::Duration::days(days);
        let recap = |days: i64| {
            Recap::compute(
                Range::All.window_from(&now, Some(ago(days).timestamp_millis())),
                now.timestamp_millis(),
                &[],
            )
        };
        // Just today: as today.
        let r = recap(0);
        assert_eq!(
            ticks(&r.window)
                .iter()
                .map(|(_, l)| l.as_str())
                .collect::<Vec<_>>(),
            ["6 AM", "Noon", "6 PM"]
        );
        let afternoon = stretch_label(&r, 14);
        assert!(
            afternoon.ends_with(" PM") && !afternoon.contains(&now.format("%a").to_string()),
            "{afternoon}"
        );
        // A few days: the day's name with the hours.
        let r = recap(3);
        assert_eq!(ticks(&r.window).len(), 4);
        assert!(
            stretch_label(&r, 0).starts_with(&ago(3).format("%a ").to_string()),
            "{}",
            stretch_label(&r, 0)
        );
        assert_eq!(summit_label(&r, 0), format!("on {}", ago(3).format("%A")));
        // Six weeks: dates.
        let r = recap(41);
        assert!(
            stretch_label(&r, 0).starts_with(&ago(41).format("%b %-d").to_string()),
            "{}",
            stretch_label(&r, 0)
        );
        assert!(summit_label(&r, 0).starts_with("on "));
        assert_eq!(ticks(&r.window).len(), 5);
        // A year: weeks, with the year on the axis.
        let r = recap(400);
        assert_eq!(r.window.bucket_ms, 7 * DAY);
        let week = stretch_label(&r, 0);
        assert!(
            week.starts_with("week of ")
                && week.ends_with(
                    &super::local(r.window.start + DAY / 2)
                        .format(", %Y")
                        .to_string()
                ),
            "{week}"
        );
        let axis = ticks(&r.window);
        assert!(
            axis.len() == 5 && axis[0].1.chars().rev().take(4).all(|c| c.is_ascii_digit()),
            "{axis:?}"
        );
        assert_eq!(super::profile_line(&r, None), "No activity yet");
        // Years: several weeks a stretch.
        let r = recap(3 * 365);
        assert!(
            stretch_label(&r, 0).contains(" – "),
            "{}",
            stretch_label(&r, 0)
        );
        assert!(summit_label(&r, 0).starts_with("in the weeks from "));
    }

    #[test]
    fn a_secret_is_named_as_its_card_names_it() {
        use super::Waiting;
        let asked = |prompt| crate::workspace::PendingPermission {
            request_id: "r".into(),
            title: Default::default(),
            detail: Default::default(),
            prompt,
            after_turn: false,
            call: None,
        };
        let secret = asked(Some(trek_agents::Prompt::Secret {
            name: "GITHUB_TOKEN".into(),
            why: "To open the pull request.".into(),
        }));
        assert_eq!(Waiting::of(Some(&secret)), Waiting::Secret);
        assert_eq!(Waiting::Secret.label(), "Secret");
        assert_eq!(Waiting::of(Some(&asked(None))), Waiting::Approval);
    }

    #[test]
    fn the_failures_tile_says_what_share_of_turns_failed() {
        let window = Range::Today.window(&chrono::Local::now());
        let mut r = Recap::compute(window, window.start, &[]);
        assert_eq!(failure_rate(&r), None);
        let rate = |r: &mut Recap, failed, turns| {
            r.failed = failed;
            r.turns = turns;
            failure_rate(r).unwrap()
        };
        assert_eq!(rate(&mut r, 88, 5_183), "1.7% of turns");
        assert_eq!(rate(&mut r, 0, 40), "0% of turns");
        assert_eq!(rate(&mut r, 1, 5_000), "Under 0.1% of turns");
        assert_eq!(rate(&mut r, 3, 12), "25% of turns");
    }
}
