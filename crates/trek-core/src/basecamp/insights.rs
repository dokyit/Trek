//! Basecamp's analytics past the recap's totals: how the work went (turns finished, failed and
//! stopped, tool calls by kind, lines changed, pull requests), how the user and their agents
//! worked together (how long agents waited on them, approvals, when they work, streaks), and the
//! threads behind any figure.
//!
//! Every figure is a sum of one thing: each thread's [`ThreadStats`] over the window. The totals
//! add those up and a click-through ([`pick`]) lists the threads whose part of the figure isn't
//! zero, so the two never disagree.

use super::{ThreadActivity, Window, model_key};
use crate::store::{Activity, ToolKind, ToolStatus, WaitKind, WaitOutcome};
use crate::types::AgentId;
use chrono::{DateTime, Datelike as _, NaiveDate, TimeZone, Timelike as _};
use std::collections::{BTreeSet, HashMap, HashSet};
use trek_i18n::{Said, said};

/// What one thread did in a window, every figure Basecamp sums.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ThreadStats {
    pub prompts: usize,
    /// Turns that ended cleanly.
    pub finished: usize,
    /// Turns that failed (as Trek recorded them).
    pub failed: usize,
    /// Turns the user (or a quit) stopped.
    pub stopped: usize,
    /// The part of its turns that ran inside the window.
    pub agent_secs: u64,
    /// Its longest turn that ended in the window, whole.
    pub longest_secs: u32,
    pub tokens: u64,
    pub cache_read: u64,
    /// Tool calls by kind (`ToolKind::ALL` order).
    pub tools: [usize; ToolKind::ALL.len()],
    pub tools_failed: usize,
    pub tools_denied: usize,
    pub lines_added: u64,
    pub lines_removed: u64,
    /// Files its edits touched (counted once a thread).
    pub files: usize,
    pub prs_opened: usize,
    pub prs_merged: usize,
    /// A sub-agent Trek started (`delegate_task`) in the window.
    pub sub_agent: bool,
    /// Times the agent asked the user and was answered, how long it waited, the longest.
    pub waits: usize,
    pub waited_ms: i64,
    pub longest_wait_ms: i64,
    pub approvals: usize,
    pub allowed: usize,
    pub denied: usize,
}

impl ThreadStats {
    pub fn turns(&self) -> usize {
        self.finished + self.failed + self.stopped
    }

    /// It did something in the window: a prompt, a turn, a report, a tool call or a wait.
    pub fn worked(&self) -> bool {
        self.prompts > 0
            || self.turns() > 0
            || self.tokens > 0
            || self.tools.iter().any(|n| *n > 0)
            || self.waits > 0
    }

    pub fn tool_calls(&self) -> usize {
        self.tools.iter().sum()
    }

    /// Sub-agents it brought in: the agent's own (its "Subagent" calls) and, for one Trek
    /// started, itself.
    pub fn sub_agents(&self) -> usize {
        self.tools[kind_ix(ToolKind::Agent)] + self.sub_agent as usize
    }
}

fn kind_ix(k: ToolKind) -> usize {
    ToolKind::ALL.iter().position(|x| *x == k).unwrap_or(0)
}

/// `t`'s part of `window`.
pub fn stats(t: &ThreadActivity, window: &Window) -> ThreadStats {
    let mut s = ThreadStats::default();
    for a in t.activity.iter().filter(|a| window.contains(a.at())) {
        match *a {
            Activity::Prompt { .. } => s.prompts += 1,
            Activity::TurnEnd { at, took_secs } | Activity::TurnStopped { at, took_secs, .. } => {
                match a {
                    Activity::TurnStopped { failed: true, .. } => s.failed += 1,
                    Activity::TurnStopped { .. } => s.stopped += 1,
                    _ => s.finished += 1,
                }
                let began = at - took_secs as i64 * 1000;
                s.agent_secs +=
                    ((at.min(window.end) - began.max(window.start)).max(0) / 1000) as u64;
                s.longest_secs = s.longest_secs.max(took_secs);
            }
        }
    }
    for u in t.usage.iter().filter(|u| window.contains(u.at)) {
        s.tokens += u.tokens.total();
        s.cache_read += u.tokens.cache_read;
    }
    let mut files: HashSet<u64> = HashSet::new();
    let mut prs: HashSet<&str> = HashSet::new();
    for e in &t.tools {
        // A pull request counts when it was opened (and merged when it was), whenever the card
        // was last saved.
        if let Some(pr) = &e.pr {
            if window.contains(pr.opened_at) && prs.insert(&pr.url) {
                s.prs_opened += 1;
            }
            if pr.merged_at.is_some_and(|m| window.contains(m)) {
                s.prs_merged += 1;
            }
        }
        if !window.contains(e.at) {
            continue;
        }
        s.tools[kind_ix(e.kind)] += 1;
        match e.status {
            ToolStatus::Failed => s.tools_failed += 1,
            ToolStatus::Denied => s.tools_denied += 1,
            _ => {}
        }
        if let Some((a, d)) = e.lines {
            s.lines_added += a as u64;
            s.lines_removed += d as u64;
        }
        if let Some(f) = e.file {
            files.insert(f);
        }
    }
    s.files = files.len();
    s.sub_agent = t.thread.parent_id.is_some() && window.contains(t.thread.created_at);
    for w in t.waits.iter().filter(|w| window.contains(w.answered_at)) {
        s.waits += 1;
        s.waited_ms += w.waited_ms();
        s.longest_wait_ms = s.longest_wait_ms.max(w.waited_ms());
        if w.kind == WaitKind::Approval {
            s.approvals += 1;
            match w.outcome {
                WaitOutcome::Allowed => s.allowed += 1,
                WaitOutcome::Denied => s.denied += 1,
                WaitOutcome::Answered => {}
            }
        }
    }
    s
}

/// A thread's figure in a top list.
#[derive(Debug, Clone, PartialEq)]
pub struct ThreadFigure {
    pub id: String,
    pub title: String,
    pub agent: AgentId,
    pub project: Option<String>,
    pub agent_secs: u64,
    pub usd: f64,
    pub turns: usize,
}

/// Agents waiting on the user, over the window.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Waits {
    pub count: usize,
    pub total_ms: i64,
    pub median_ms: i64,
    pub longest_ms: i64,
    pub approvals: usize,
    pub allowed: usize,
    pub denied: usize,
}

impl Waits {
    pub fn average_ms(&self) -> i64 {
        if self.count == 0 {
            0
        } else {
            self.total_ms / self.count as i64
        }
    }
}

/// Days in a row with work: the run that reaches today (or yesterday: today may be young), and
/// the longest run, with the day it began.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Streaks {
    pub current: usize,
    pub current_from: Option<NaiveDate>,
    pub longest: usize,
    pub longest_from: Option<NaiveDate>,
}

/// The analytics of one window.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Insights {
    pub finished: usize,
    pub failed: usize,
    pub stopped: usize,
    pub agent_secs: u64,
    /// The longest turn: how long, and its thread.
    pub longest: Option<(u32, String)>,
    pub sub_agents: usize,
    /// Tool calls by kind, `ToolKind::ALL` order.
    pub tools: [usize; ToolKind::ALL.len()],
    pub tools_failed: usize,
    pub tools_denied: usize,
    pub files: usize,
    pub lines_added: u64,
    pub lines_removed: u64,
    pub prs_opened: usize,
    pub prs_merged: usize,
    pub waits: Waits,
    /// Prompts by weekday (Monday first) and local hour.
    pub heatmap: [[u32; 24]; 7],
    /// Days with a prompt or a turn in the window.
    pub active_days: usize,
    pub tokens: u64,
    pub cache_read: u64,
    /// Most agent time first.
    pub top_by_time: Vec<ThreadFigure>,
    /// Most API cost first.
    pub top_by_cost: Vec<ThreadFigure>,
}

/// How many threads a top list holds.
pub const TOP: usize = 6;

impl Insights {
    pub fn turns(&self) -> usize {
        self.finished + self.failed + self.stopped
    }

    pub fn average_turn_secs(&self) -> u64 {
        match self.turns() {
            0 => 0,
            n => self.agent_secs / n as u64,
        }
    }

    pub fn tool_calls(&self) -> usize {
        self.tools.iter().sum()
    }

    pub fn tool_count(&self, k: ToolKind) -> usize {
        self.tools[kind_ix(k)]
    }

    /// Share of the tokens read from a cache, in percent.
    pub fn cache_share(&self) -> Option<f32> {
        (self.tokens > 0).then(|| self.cache_read as f32 / self.tokens as f32 * 100.)
    }

    /// The heatmap's busiest cell.
    pub fn heat_max(&self) -> u32 {
        self.heatmap
            .iter()
            .flat_map(|r| r.iter())
            .copied()
            .max()
            .unwrap_or(0)
    }

    pub fn compute<Tz: TimeZone>(window: &Window, tz: &Tz, threads: &[ThreadActivity]) -> Insights {
        let mut out = Insights::default();
        let mut waits: Vec<i64> = vec![];
        let mut days: BTreeSet<NaiveDate> = BTreeSet::new();
        let mut figures: Vec<ThreadFigure> = vec![];
        let mut prices = Prices::default();
        for t in threads {
            let s = stats(t, window);
            if !s.worked() && s.prs_opened == 0 && s.prs_merged == 0 {
                continue;
            }
            out.finished += s.finished;
            out.failed += s.failed;
            out.stopped += s.stopped;
            out.agent_secs += s.agent_secs;
            if s.longest_secs > 0
                && out
                    .longest
                    .as_ref()
                    .is_none_or(|(l, _)| s.longest_secs > *l)
            {
                out.longest = Some((s.longest_secs, t.thread.id.clone()));
            }
            out.sub_agents += s.sub_agents();
            for (a, b) in out.tools.iter_mut().zip(s.tools) {
                *a += b;
            }
            out.tools_failed += s.tools_failed;
            out.tools_denied += s.tools_denied;
            out.files += s.files;
            out.lines_added += s.lines_added;
            out.lines_removed += s.lines_removed;
            out.prs_opened += s.prs_opened;
            out.prs_merged += s.prs_merged;
            out.tokens += s.tokens;
            out.cache_read += s.cache_read;
            out.waits.count += s.waits;
            out.waits.total_ms += s.waited_ms;
            out.waits.longest_ms = out.waits.longest_ms.max(s.longest_wait_ms);
            out.waits.approvals += s.approvals;
            out.waits.allowed += s.allowed;
            out.waits.denied += s.denied;
            waits.extend(
                t.waits
                    .iter()
                    .filter(|w| window.contains(w.answered_at))
                    .map(|w| w.waited_ms()),
            );
            for a in t.activity.iter().filter(|a| window.contains(a.at())) {
                let Some(local) = tz.timestamp_millis_opt(a.at()).single() else {
                    continue;
                };
                days.insert(local.date_naive());
                if let Activity::Prompt { .. } = a {
                    out.heatmap[local.weekday().num_days_from_monday() as usize]
                        [local.hour() as usize] += 1;
                }
            }
            if s.agent_secs > 0 || s.tokens > 0 {
                figures.push(ThreadFigure {
                    id: t.thread.id.clone(),
                    title: t.thread.title.clone(),
                    agent: t.thread.agent.clone(),
                    project: t.project.clone(),
                    agent_secs: s.agent_secs,
                    usd: thread_usd(t, window, &mut prices),
                    turns: s.turns(),
                });
            }
        }
        waits.sort_unstable();
        out.waits.median_ms = match waits.len() {
            0 => 0,
            n if n % 2 == 1 => waits[n / 2],
            n => (waits[n / 2 - 1] + waits[n / 2]) / 2,
        };
        out.active_days = days.len();
        let mut by_time: Vec<ThreadFigure> = figures
            .iter()
            .filter(|f| f.agent_secs > 0)
            .cloned()
            .collect();
        by_time.sort_by(|a, b| b.agent_secs.cmp(&a.agent_secs).then(a.id.cmp(&b.id)));
        by_time.truncate(TOP);
        figures.retain(|f| f.usd > 0.);
        figures.sort_by(|a, b| b.usd.total_cmp(&a.usd).then(a.id.cmp(&b.id)));
        figures.truncate(TOP);
        out.top_by_time = by_time;
        out.top_by_cost = figures;
        out
    }
}

/// Prices looked up once per agent, model and (UTC) day: pricing every report of thousands of
/// threads through the model table one by one is slow, and a price is linear in the tokens.
#[derive(Default)]
pub struct Prices(HashMap<(String, String, i64), Option<crate::pricing::Rates>>);

impl Prices {
    /// What `u` cost: as recorded, else at API prices for `model` (`None`: unpriced, nothing).
    pub fn usd(&mut self, u: &crate::store::UsageRow, model: Option<&str>) -> f64 {
        if let Some(c) = u.cost {
            return c.usd;
        }
        let Some(model) = model else {
            return 0.;
        };
        let key = (
            u.agent.key(),
            model.to_string(),
            u.at.div_euclid(86_400_000),
        );
        self.0
            .entry(key)
            .or_insert_with(|| crate::pricing::rates_on(model, &u.agent, u.at))
            .map_or(0., |r| r.cost(&u.tokens, 0))
    }
}

/// What `t`'s reports in `window` cost at API prices (a report that names no model as its
/// thread's), as Basecamp's tables price them.
pub fn thread_usd(t: &ThreadActivity, window: &Window, prices: &mut Prices) -> f64 {
    t.usage
        .iter()
        .filter(|u| window.contains(u.at))
        .map(|u| prices.usd(u, u.model.as_deref().or(t.thread.model.as_deref())))
        .sum()
}

/// Days in a row with a prompt or a turn, across everything gathered, as of `now`.
pub fn streaks<Tz: TimeZone>(threads: &[ThreadActivity], now: &DateTime<Tz>) -> Streaks {
    let tz = now.timezone();
    let days: BTreeSet<NaiveDate> = threads
        .iter()
        .flat_map(|t| t.activity.iter())
        .filter_map(|a| tz.timestamp_millis_opt(a.at()).single())
        .map(|d| d.date_naive())
        .collect();
    let mut out = Streaks::default();
    let mut run: Option<(NaiveDate, NaiveDate)> = None;
    let mut runs: Vec<(NaiveDate, usize)> = vec![];
    for d in days {
        run = match run {
            Some((from, last)) if d == last + chrono::Duration::days(1) => Some((from, d)),
            Some((from, last)) => {
                runs.push((from, (last - from).num_days() as usize + 1));
                Some((d, d))
            }
            None => Some((d, d)),
        };
    }
    let today = now.date_naive();
    if let Some((from, last)) = run {
        runs.push((from, (last - from).num_days() as usize + 1));
        if last >= today - chrono::Duration::days(1) {
            out.current = (last - from).num_days() as usize + 1;
            out.current_from = Some(from);
        }
    }
    if let Some((from, n)) = runs.iter().max_by_key(|(from, n)| (*n, *from)) {
        out.longest = *n;
        out.longest_from = Some(*from);
    }
    out
}

/// What a click on a figure asks for: the threads behind it.
#[derive(Debug, Clone, PartialEq)]
pub enum Pick {
    /// Everything that worked in the window.
    All,
    /// What worked in a part of it (a bar, a streak), unix ms, `to` exclusive.
    Span {
        from: i64,
        to: i64,
    },
    Agent(AgentId),
    Model {
        agent: AgentId,
        model: Option<String>,
    },
    /// A project by id; `None`, threads in none.
    Project(Option<String>),
    Finished,
    Failed,
    Stopped,
    Tool(ToolKind),
    /// Threads whose edits changed lines.
    Lines,
    PrsOpened,
    PrsMerged,
    SubAgents,
    Waited,
    Approvals,
    /// Prompts sent on a weekday (Monday 0) in a local hour.
    Hour {
        weekday: u8,
        hour: u8,
    },
    Cached,
}

/// A thread behind a figure: `n` is its part of the figure (what it's ranked by).
#[derive(Debug, Clone, PartialEq)]
pub struct Picked {
    pub id: String,
    pub title: String,
    pub agent: AgentId,
    pub project: Option<String>,
    pub sub_agent: bool,
    pub agent_secs: u64,
    pub usd: f64,
    pub turns: usize,
    pub n: u64,
    /// How long the agent waited on the user in the window, in all, and its longest wait (ms).
    pub waited_ms: i64,
    pub longest_wait_ms: i64,
    /// For the failed turns: why each failed, most often first, with how many times
    /// (`with_reasons`).
    pub reasons: Vec<(Said, usize)>,
}

/// Give each of `picked` the reasons its turns in `failed` failed: the same reason once, with
/// a count, most often (then most recent) first. A failure with no recorded reason says so.
pub fn with_reasons(picked: &mut [Picked], failed: &[crate::store::FailedTurn]) {
    for p in picked.iter_mut() {
        let mut reasons: Vec<(Said, usize)> = vec![];
        // Latest first, as the store gives them.
        for f in failed.iter().filter(|f| f.thread_id == p.id) {
            let why = f
                .reason
                .as_deref()
                .map(|r| r.lines().next().unwrap_or(r).trim())
                .filter(|r| !r.is_empty())
                .map_or_else(|| said!("basecamp-no-reason"), Said::from);
            match reasons.iter_mut().find(|(r, _)| *r == why) {
                Some((_, n)) => *n += 1,
                None => reasons.push((why, 1)),
            }
        }
        reasons.sort_by_key(|r| std::cmp::Reverse(r.1));
        p.reasons = reasons;
    }
}

/// The threads behind `pick` in `window`, the biggest part first.
pub fn pick<Tz: TimeZone>(
    window: &Window,
    tz: &Tz,
    threads: &[ThreadActivity],
    pick: &Pick,
) -> Vec<Picked> {
    let window = match pick {
        Pick::Span { from, to } => Window {
            start: (*from).max(window.start),
            end: (*to).min(window.end),
            ..*window
        },
        _ => *window,
    };
    let mut out = vec![];
    let mut prices = Prices::default();
    for t in threads {
        let s = stats(t, &window);
        let named = |m: Option<&str>| m.map(model_key);
        let n: u64 = match pick {
            Pick::All | Pick::Span { .. } => {
                if s.worked() {
                    s.agent_secs.max(1)
                } else {
                    0
                }
            }
            Pick::Agent(a) => {
                let mine = &t.thread.agent == a && (s.turns() > 0 || s.prompts > 0);
                let reported: u64 = t
                    .usage
                    .iter()
                    .filter(|u| window.contains(u.at) && &u.agent == a)
                    .map(|u| u.tokens.total())
                    .sum();
                if mine {
                    s.agent_secs.max(1)
                } else {
                    reported.min(1)
                }
            }
            Pick::Model { agent, model } => {
                let key = named(model.as_deref());
                let thread_model = &t.thread.agent == agent
                    && named(t.thread.model.as_deref()) == key
                    && s.turns() > 0;
                let tokens: u64 = t
                    .usage
                    .iter()
                    .filter(|u| {
                        window.contains(u.at)
                            && &u.agent == agent
                            && named(u.model.as_deref().or(t.thread.model.as_deref())) == key
                    })
                    .map(|u| u.tokens.total())
                    .sum();
                if tokens > 0 {
                    tokens
                } else {
                    thread_model as u64
                }
            }
            Pick::Project(id) => {
                let ours = match id {
                    Some(id) => t.thread.project_id.as_ref() == Some(id) && t.project.is_some(),
                    None => t.thread.project_id.is_none() || t.project.is_none(),
                };
                if ours && s.worked() {
                    s.agent_secs.max(1)
                } else {
                    0
                }
            }
            Pick::Finished => s.finished as u64,
            Pick::Failed => s.failed as u64,
            Pick::Stopped => s.stopped as u64,
            Pick::Tool(k) => s.tools[kind_ix(*k)] as u64,
            Pick::Lines => s.lines_added + s.lines_removed,
            Pick::PrsOpened => s.prs_opened as u64,
            Pick::PrsMerged => s.prs_merged as u64,
            Pick::SubAgents => s.sub_agents() as u64,
            Pick::Waited => s.waited_ms.max(s.waits as i64) as u64,
            Pick::Approvals => s.approvals as u64,
            Pick::Hour { weekday, hour } => t
                .activity
                .iter()
                .filter(|a| matches!(a, Activity::Prompt { .. }) && window.contains(a.at()))
                .filter_map(|a| tz.timestamp_millis_opt(a.at()).single())
                .filter(|d| {
                    d.weekday().num_days_from_monday() == *weekday as u32
                        && d.hour() == *hour as u32
                })
                .count() as u64,
            Pick::Cached => s.cache_read,
        };
        if n == 0 {
            continue;
        }
        out.push(Picked {
            id: t.thread.id.clone(),
            title: t.thread.title.clone(),
            agent: t.thread.agent.clone(),
            project: t.project.clone(),
            sub_agent: t.thread.parent_id.is_some(),
            agent_secs: s.agent_secs,
            usd: thread_usd(t, &window, &mut prices),
            turns: s.turns(),
            n,
            waited_ms: s.waited_ms,
            longest_wait_ms: s.longest_wait_ms,
            reasons: vec![],
        });
    }
    out.sort_by(|a, b| {
        b.n.cmp(&a.n)
            .then(b.agent_secs.cmp(&a.agent_secs))
            .then(a.id.cmp(&b.id))
    });
    out
}
