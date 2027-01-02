//! The Usage card's data: what each agent says of its plan and limits, read off the main thread,
//! each agent on its own (one slow CLI doesn't hold the others back), again shortly after a turn
//! on it ends, and kept across launches so the card has numbers from the first frame (marked
//! with when they were read until they're read again). Also the tokens Trek recorded for each
//! agent today, for the agents with no plan limits to show, and which agents the card shows
//! (`Settings::usage`, up to three). Only those have their usage read: the others' commands and
//! models are read once, without it.

use super::{Prefs, Workspace, devin_agent};
use gpui_kit::Context;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use trek_agents::limits::Outlook;
use trek_agents::{AgentStatus, ResetCredit, UsageLimit};
use trek_core::AgentId;
use trek_core::basecamp::Range;
use trek_core::limit::LimitScope;
use trek_core::pricing::Spend;
use trek_core::settings::USAGE_SHOWN_MAX;
use trek_i18n::{Said, said, t};

/// Reads an agent's account, plan, commands and models, and its limits when the flag is set,
/// answering on the channel. Claude Code's and Codex's own report (`claude_status`,
/// `codex_status`, or `claude_commands`, `codex_commands` without the usage) by default; tests
/// answer for any agent.
pub type UsageFetch =
    Rc<dyn Fn(&AgentId, &Path, bool) -> async_channel::Receiver<Result<AgentStatus, String>>>;

/// The shortest time between two reads of one agent's usage, unless one is asked for (`/usage`,
/// a limit hit with no reset known).
pub(super) const READ_EVERY_MS: i64 = 30_000;
/// Grok's plan usage opens its dashboard. Read it far less often than a CLI status call.
pub(super) const GROK_READ_EVERY_MS: i64 = 10 * 60_000;
/// Claude Code's plan usage comes from Anthropic's servers, which answer slowly when asked often:
/// read it less often than the others.
const CLAUDE_READ_EVERY_MS: i64 = 120_000;

/// How often `agent`'s usage is read while the card shows it.
fn read_every(agent: &AgentId) -> i64 {
    match agent {
        AgentId::ClaudeCode => CLAUDE_READ_EVERY_MS,
        _ => READ_EVERY_MS,
    }
}

/// What the Usage card says when reading an agent's usage failed: a sentence, with the error
/// itself in the log. A sign-in problem says so; anything else says it will be tried again.
pub fn usage_failure(raw: &str) -> Said {
    let lower = raw.to_lowercase();
    if [
        "signed in",
        "log in",
        "login",
        "sign in",
        "unauthorized",
        "auth",
    ]
    .iter()
    .any(|w| lower.contains(w))
    {
        said!("usage-signed-out")
    } else {
        said!("usage-read-failed")
    }
}

#[cfg(test)]
mod failure_tests {
    use super::usage_failure;

    #[test]
    fn a_failed_read_is_a_sentence_not_the_error_chain() {
        let raw = "failed to spawn claude: No such file or directory (os error 2)";
        let said = usage_failure(raw);
        assert!(
            !said.contains("os error") && said.starts_with("Couldn't read"),
            "{said}"
        );
        assert!(
            usage_failure("Claude Code isn't signed in. Run claude login")
                .starts_with("Not signed in")
        );
    }
}

/// Claude Code's or Codex's own report, with its usage or without, read on Trek's tokio runtime.
pub fn read_agent(
    agent: &AgentId,
    cwd: &Path,
    with_usage: bool,
) -> async_channel::Receiver<Result<AgentStatus, String>> {
    let (tx, rx) = async_channel::bounded(1);
    let (agent, cwd) = (agent.clone(), cwd.to_path_buf());
    trek_core::runtime().spawn(async move {
        let status = match (agent, with_usage) {
            (AgentId::ClaudeCode, true) => trek_agents::claude_status(&cwd).await,
            (AgentId::ClaudeCode, false) => trek_agents::claude_commands(&cwd).await,
            (AgentId::Acp(id), _) if id == "grok" => trek_agents::grok_status().await,
            (_, true) => trek_agents::codex_status(&cwd).await,
            (_, false) => trek_agents::codex_commands(&cwd).await,
        };
        let _ = tx.send(status.map_err(|e| e.to_string())).await;
    });
    rx
}

/// What an agent last said of its plan and limits, and when: kept in `usage.json` in the data
/// folder.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    pub read_at: i64,
    #[serde(default)]
    pub plan: Option<String>,
    #[serde(default)]
    pub limits: Vec<UsageLimit>,
    #[serde(default, serialize_with = "super::carry::in_english")]
    pub note: Option<Said>,
}

impl Snapshot {
    pub(super) fn of(status: &AgentStatus, read_at: i64) -> Snapshot {
        Snapshot {
            read_at,
            plan: status.plan.clone(),
            limits: status.limits.clone(),
            note: status.note.clone(),
        }
    }
}

fn snapshots_file() -> PathBuf {
    trek_core::paths::data_dir().join("usage.json")
}

/// The snapshots kept last time (none when there's no file, or it can't be read).
pub fn load_snapshots() -> HashMap<String, Snapshot> {
    std::fs::read(snapshots_file())
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

/// `limits`, read some time ago, as they are at `now`: windows that have reset since are empty.
fn read_before(limits: &[UsageLimit], now: i64) -> Vec<UsageLimit> {
    let limits = limits.iter().map(|l| match l.resets_at {
        Some(at) if at <= now => UsageLimit {
            percent: 0.,
            resets_at: None,
            ..l.clone()
        },
        _ => l.clone(),
    });
    limits.collect()
}

/// Whether `now` is of another login than `old` was.
fn other_login(old: &AgentStatus, now: &AgentStatus) -> bool {
    old.account.is_some() && old.account != now.account
}

/// `st` with the limits its login gave last, marked as such, when the plan's didn't come this time:
/// meters don't go blank on a slow answer. They're `old`'s, of the same account, or before any
/// reading of this run `cached`'s. The answer as it is, `Err`, when they came.
pub(super) fn with_last_limits(
    st: AgentStatus,
    old: Option<&AgentStatus>,
    cached: Option<&Snapshot>,
    now: i64,
) -> Result<AgentStatus, AgentStatus> {
    if !st.limits.is_empty() || st.error.as_deref() != Some(trek_agents::USAGE_LATE) {
        return Err(st);
    }
    // (A snapshot doesn't say whose it is: after a change of login in this run it's the other's.)
    let cached = cached.filter(|c| !c.limits.is_empty() && c.plan == st.plan);
    let cached = cached.filter(|_| !old.is_some_and(|o| other_login(o, &st)));
    let old = old.filter(|o| !o.limits.is_empty() && o.account == st.account);
    let (limits, note) = match (old, cached) {
        (Some(o), _) => (&o.limits[..], &o.note),
        (None, Some(c)) => (&c.limits[..], &c.note),
        (None, None) => (&[][..], &None),
    };
    let error = match limits {
        [] => said!("usage-late"),
        _ => said!("usage-old-reading"),
    };
    Ok(AgentStatus {
        limits: read_before(limits, now),
        resets: old.map(|o| o.resets.clone()).unwrap_or_default(),
        note: note.clone(),
        error: Some(error),
        ..st
    })
}

#[cfg(test)]
mod last_limits_tests {
    use super::*;

    fn weekly(percent: f32, resets_at: Option<i64>) -> UsageLimit {
        UsageLimit {
            label: "Weekly limit".into(),
            percent,
            resets_at,
            window: "7d".into(),
        }
    }

    fn said(account: &str, limits: Vec<UsageLimit>) -> AgentStatus {
        AgentStatus {
            account: Some(account.into()),
            plan: Some("Plan".into()),
            error: limits.is_empty().then(|| trek_agents::USAGE_LATE.into()),
            limits,
            ..Default::default()
        }
    }

    #[test]
    fn limits_that_dont_come_are_the_last_ones_of_the_same_login() {
        let late = || said("a@example.com", vec![]);
        let old = said("a@example.com", vec![weekly(40., Some(10))]);
        let kept = with_last_limits(late(), Some(&old), None, 5).expect("late");
        assert_eq!(kept.limits, old.limits);
        let reset = with_last_limits(late(), Some(&old), None, 10).expect("late");
        assert_eq!(reset.limits, [weekly(0., None)], "reset since");

        let other = said("b@example.com", vec![weekly(40., None)]);
        let none = with_last_limits(late(), Some(&other), None, 5).expect("late");
        assert!(none.limits.is_empty(), "another account's aren't its");

        let mut cached = Snapshot::of(&old, 1);
        let none = with_last_limits(late(), Some(&other), Some(&cached), 5).expect("late");
        assert!(none.limits.is_empty(), "nor what was kept of it");

        // Nothing read in this run: what an earlier one kept.
        let kept = with_last_limits(late(), None, Some(&cached), 5).expect("late");
        assert_eq!(kept.limits, old.limits);
        assert!(kept.error.is_some_and(|e| e.contains("last reading")));
        cached.plan = Some("Another plan".into());
        let none = with_last_limits(late(), None, Some(&cached), 5).expect("late");
        assert!(none.limits.is_empty());

        assert!(with_last_limits(old.clone(), Some(&other), None, 5).is_err());
    }
}

/// One provider's row on the Usage card, as it's drawn.
#[derive(Debug, Clone, PartialEq)]
pub struct UsageRow {
    pub agent: AgentId,
    pub plan: Option<String>,
    pub limits: Vec<UsageLimit>,
    /// It said it has no plan limits (signed in, nothing to show).
    pub no_limits: bool,
    pub error: Option<Said>,
    pub note: Option<Said>,
    pub resets: Vec<ResetCredit>,
    /// Shown from what was read at this time (unix ms), in an earlier run: not read again yet.
    pub as_of: Option<i64>,
    /// Tokens Trek recorded for it today, and what they cost.
    pub today: Option<(u64, Spend)>,
    /// The account of its agent's it's about (`workspace::accounts`). `None`: its normal login.
    pub account: Option<String>,
}

impl UsageRow {
    /// As the agent said it this run.
    pub(super) fn of_status(
        agent: AgentId,
        st: &AgentStatus,
        today: Option<(u64, Spend)>,
    ) -> UsageRow {
        UsageRow {
            no_limits: st.limits.is_empty() && st.error.is_none(),
            plan: st.plan.clone(),
            limits: st.limits.clone(),
            error: st.error.clone(),
            note: st.note.clone(),
            resets: st.resets.clone(),
            as_of: None,
            today,
            agent,
            account: None,
        }
    }

    /// As it said it in an earlier run, with when: windows that have reset since show empty again.
    pub(super) fn of_snapshot(
        agent: AgentId,
        s: &Snapshot,
        now: i64,
        today: Option<(u64, Spend)>,
    ) -> UsageRow {
        UsageRow {
            no_limits: s.limits.is_empty(),
            plan: s.plan.clone(),
            limits: read_before(&s.limits, now),
            error: None,
            note: s.note.clone(),
            resets: vec![],
            as_of: Some(s.read_at),
            today,
            agent,
            account: None,
        }
    }

    /// Nothing known of it yet.
    pub(super) fn empty(agent: AgentId, today: Option<(u64, Spend)>) -> UsageRow {
        UsageRow {
            agent,
            plan: None,
            limits: vec![],
            no_limits: false,
            error: None,
            note: None,
            resets: vec![],
            as_of: None,
            today,
            account: None,
        }
    }
}

/// What the Usage card says under its title (`Workspace::usage_summary`).
#[derive(Debug, Clone, PartialEq)]
pub struct UsageSummary {
    /// Whose plan it is, and where it's heading.
    pub outlook: Option<(String, Outlook)>,
    /// Who has the most left, and how many percent, when that plan is low or out.
    pub most_room: Option<(String, f32)>,
}

/// The limit with the least left.
fn nearest(limits: &[UsageLimit]) -> Option<&UsageLimit> {
    limits.iter().max_by(|a, b| a.percent.total_cmp(&b.percent))
}

impl Workspace {
    /// Every provider the Usage card can show, in the agent picker's order: the agents ready to
    /// use, then any others something is known of (kept from an earlier run, or used today),
    /// Claude Code and Codex first. Agents turned off in Settings aren't offered.
    pub fn usage_providers(&self) -> Vec<AgentId> {
        let mut out = self.offered_agents();
        let mut known: Vec<&String> = self
            .agent_status
            .keys()
            .chain(self.usage_cached.keys())
            .chain(self.usage_today.keys())
            .collect();
        let rank = |k: &str| match k {
            "claude-code" => 0,
            "codex" => 1,
            _ => 2,
        };
        known.sort_by(|a, b| rank(a).cmp(&rank(b)).then(a.cmp(b)));
        for key in known {
            let agent = AgentId::from_key(key);
            if !out.contains(&agent) && !self.second_grok_build(&agent) {
                out.push(agent);
            }
        }
        out.retain(|a| !self.settings.disabled_agents.contains(&a.key()));
        out
    }

    /// Whether `agent` reports a plan Trek can put on the card before a read comes back.
    fn reports_plan(&self, agent: &AgentId) -> bool {
        matches!(agent, AgentId::ClaudeCode | AgentId::Codex) || *agent == super::grok_agent()
    }

    /// Whether there's anything to show of `agent`'s usage. Claude Code, Codex and Grok report
    /// their plan's: once found, before it's read.
    fn has_usage(&self, agent: &AgentId) -> bool {
        let key = agent.key();
        self.usage_status(&key).is_some()
            || self.usage_cached.contains_key(&key)
            || self.usage_today.get(&key).is_some_and(|(n, _)| *n > 0)
            || (self.reports_plan(agent) && self.agent_ready(agent))
    }

    /// What `key`'s agent said this run, if that included its usage.
    pub fn usage_status(&self, key: &str) -> Option<&AgentStatus> {
        self.agent_status
            .get(key)
            .filter(|_| !self.usage_unread.contains(key))
    }

    /// The providers the Usage card shows: the ones picked (`Settings::usage`), else the first
    /// few with usage to show. Never more than `USAGE_SHOWN_MAX`.
    pub fn usage_shown(&self) -> Vec<AgentId> {
        let all = self.usage_providers();
        match &self.settings.usage.shown {
            Some(keys) => all
                .into_iter()
                .filter(|a| keys.contains(&a.key()))
                .take(USAGE_SHOWN_MAX)
                .collect(),
            None => all
                .into_iter()
                .filter(|a| self.has_usage(a))
                .take(USAGE_SHOWN_MAX)
                .collect(),
        }
    }

    /// The user picked the providers rather than leaving it to Trek.
    pub fn usage_picked(&self) -> bool {
        self.settings.usage.shown.is_some()
    }

    /// Show `agent` on the Usage card, or stop showing it. Showing a fourth is refused (false):
    /// one goes first. What's on the card now becomes the pick.
    pub fn toggle_usage_shown(&mut self, agent: &AgentId, cx: &mut Context<Self>) -> bool {
        let mut keys: Vec<String> = self.usage_shown().iter().map(AgentId::key).collect();
        let key = agent.key();
        match keys.iter().position(|k| *k == key) {
            Some(i) => {
                keys.remove(i);
            }
            None if keys.len() >= USAGE_SHOWN_MAX => return false,
            None => keys.push(key),
        }
        self.settings.usage.shown = Some(keys);
        self.save_settings(cx);
        // Usage is read only while the card shows it: now, what was kept shows meanwhile.
        if self.usage_shown().contains(agent) {
            if *agent == devin_agent() {
                self.refresh_devin_usage(cx);
            } else if *agent == super::grok_agent() {
                self.refresh_grok_usage(cx);
            } else {
                self.fetch_usage(agent.clone(), false, cx);
            }
        }
        true
    }

    /// Leave it to Trek again: the first few providers with usage to show (read now, if not
    /// lately).
    pub fn show_usage_automatically(&mut self, cx: &mut Context<Self>) {
        self.settings.usage.shown = None;
        self.save_settings(cx);
        self.refresh_usage(cx);
    }

    /// The Usage card's rows, for the providers it shows. What an agent said this run is shown
    /// as it is; what it said in an earlier run is shown with when (windows that have reset
    /// since are shown empty again) until it's read again.
    /// The provider in use and the model it runs: the open thread's, or what the composer starts
    /// a thread with (on a draft, in Settings or Basecamp).
    pub fn usage_in_use(&self) -> (AgentId, Option<String>) {
        if let Some(t) = self.current_thread() {
            return (t.agent.clone(), t.model.clone());
        }
        (
            self.draft_prefs.agent.clone(),
            self.draft_prefs.model.clone(),
        )
    }

    /// What the footer's usage pill shows: the nearest limit of the provider in use
    /// (`usage_in_use`), counting a model's own limit ("Weekly · Fable") only while that model
    /// is the one in use; the nearest of any provider shown when that one reports no limits.
    pub fn usage_focus(&self) -> Option<(AgentId, UsageLimit)> {
        let (agent, model) = self.usage_in_use();
        let account = match self.current_thread() {
            Some(t) => t.account.clone(),
            None => self.draft_prefs.account.clone(),
        };
        self.usage_focus_on(agent, model, account.as_deref())
    }

    /// `usage_focus` for `agent` running `model` on `account` (a thread window's thread, say):
    /// that account's limits, while it reports any.
    pub fn usage_focus_on(
        &self,
        agent: AgentId,
        model: Option<String>,
        account: Option<&str>,
    ) -> Option<(AgentId, UsageLimit)> {
        let row = self.focus_row(agent, model, account)?;
        let nearest = nearest(&row.limits)?.clone();
        Some((row.agent, nearest))
    }

    /// The reading `usage_focus_on` picks its limit from, with only the limits that count there.
    /// The last resort, when `agent` reports none, is the row with the nearest limit of any.
    fn focus_row(
        &self,
        agent: AgentId,
        model: Option<String>,
        account: Option<&str>,
    ) -> Option<UsageRow> {
        let model = model
            .or_else(|| self.default_model_for(&agent).map(|m| m.id))
            .unwrap_or_default()
            .to_lowercase();
        let counting = |mut row: UsageRow| {
            row.limits
                .retain(|l| match trek_agents::limits::model_of(l) {
                    Some(family) => model.contains(&family.to_lowercase()),
                    None => true,
                });
            (!row.limits.is_empty()).then_some(row)
        };
        let on_account = account.and_then(|id| {
            self.account_rows(&agent)
                .into_iter()
                .find(|r| r.account.as_deref() == Some(id))
        });
        let rows = self.usage_rows();
        on_account
            .and_then(counting)
            .or_else(|| {
                let row = rows.iter().find(|r| r.agent == agent)?;
                counting(row.clone())
            })
            // In use, but not one of the rows the card shows: its own last reading, the way the
            // pill follows Claude, Codex and Devin when they are the model in use.
            .or_else(|| self.usage_reading(&agent).and_then(counting))
            .or_else(|| {
                let fullest = |r: &UsageRow| nearest(&r.limits).map_or(-1., |l| l.percent);
                rows.into_iter()
                    .filter(|r| !r.limits.is_empty())
                    .max_by(|a, b| fullest(a).total_cmp(&fullest(b)))
            })
    }

    /// What the Usage card says under its title, of the plan the footer's pill is about: how long
    /// it lasts at its pace (`trek_agents::limits::outlook`), and who has the most room once it's
    /// low or out. `None` with nothing to say.
    pub fn usage_summary(&self) -> Option<UsageSummary> {
        let (agent, model) = self.usage_in_use();
        let account = match self.current_thread() {
            Some(t) => t.account.clone(),
            None => self.draft_prefs.account.clone(),
        };
        let now = self.now();
        let mut row = self.focus_row(agent.clone(), model.clone(), account.as_deref())?;
        // Another agent's, with nothing known of the one in use: its account's limits alone.
        // And never one that's about something Trek can't name.
        let same_agent = row.agent == agent;
        row.limits.retain(|l| {
            !l.label.contains("(scoped)")
                && (same_agent || trek_agents::limits::model_of(l).is_none())
        });
        self.use_up_limits_met(&mut row, model.filter(|_| same_agent), now);
        let read_at = |l: &UsageLimit| self.limit_read_at(&row, l);
        let said = trek_agents::limits::plan_outlook(&row.limits, read_at, now);
        let outlook = said.map(|(outlook, l)| {
            let of = match outlook {
                Outlook::Lasts => None,
                _ => trek_agents::limits::model_of(l),
            };
            (self.usage_name(&row, of), outlook)
        });
        let left = crate::limit_bar::remaining(nearest(&row.limits)?.percent);
        let most_room = crate::limit_bar::is_low(left)
            .then(|| self.most_room(&row, left))
            .flatten();
        (outlook.is_some() || most_room.is_some()).then_some(UsageSummary { outlook, most_room })
    }

    /// The limits threads met on `row`'s plan are used up, whatever its last reading says of them:
    /// that's from before, and a newer one that shows room takes them off the list
    /// (`limits_met`). One about a model counts while that's the `model` in use.
    fn use_up_limits_met(&self, row: &mut UsageRow, model: Option<String>, now: i64) {
        use trek_agents::limits::is_about;
        let model = model.unwrap_or_default().to_lowercase();
        for (scope, resets_at) in self.limits_met(&row.agent, row.account.as_deref(), now) {
            if let Some(l) = row.limits.iter_mut().find(|l| is_about(l, &scope)) {
                l.percent = 100.;
                l.resets_at = resets_at.or(l.resets_at.filter(|at| *at > now));
                continue;
            }
            // Not one of those its agent reports.
            let label = match &scope {
                LimitScope::Model(name) if !model.contains(&name.to_lowercase()) => continue,
                LimitScope::Model(name) => format!("Limit · {name}"),
                _ => String::new(),
            };
            row.limits.push(UsageLimit {
                label,
                percent: 100.,
                resets_at,
                window: String::new(),
            });
        }
    }

    /// Of the plans on the card other than `than`'s, the one with the most left in its fullest
    /// limit, if that's more than `left`: its name, and how much. Only those that can be used now,
    /// with a reading that isn't old.
    fn most_room(&self, than: &UsageRow, left: f32) -> Option<(String, f32)> {
        let now = self.now();
        let ready = self.ready_agents_found();
        let room = |row: &UsageRow| {
            // The oldest of its figures; none where one's of unknown age.
            let read_at = (row.limits.iter())
                .map(|l| self.limit_read_at(row, l))
                .min()
                .flatten()?;
            let usable = ready.contains(&row.agent)
                && (&row.agent, &row.account) != (&than.agent, &than.account)
                && now - read_at <= trek_agents::limits::PACE_READING_MS
                && !self.met_a_limit(&row.agent, row.account.as_deref(), now);
            row.limits
                .iter()
                .filter(|_| usable)
                .filter(|l| trek_agents::limits::model_of(l).is_none())
                .filter(|l| !l.label.contains("(scoped)") && l.percent.is_finite())
                .map(|l| crate::limit_bar::remaining(l.percent))
                .min_by(f32::total_cmp)
        };
        let mut best: Option<(UsageRow, f32)> = None;
        for row in self.usage_rows() {
            let accounts = self.account_rows(&row.agent);
            for row in std::iter::once(row).chain(accounts) {
                let most = best.as_ref().map_or(left, |(_, most)| *most);
                if let Some(room) = room(&row).filter(|room| *room > most) {
                    best = Some((row, room));
                }
            }
        }
        best.map(|(row, room)| (self.usage_name(&row, None), room))
    }

    /// What a sentence calls `row`'s plan, or `of`, a model with a limit of its own on it: with
    /// its account once the agent has more than one.
    fn usage_name(&self, row: &UsageRow, of: Option<&str>) -> String {
        let name = of.map_or_else(|| row.agent.display_name(), str::to_string);
        match self.usage_row_label(row) {
            Some(account) => t!("usage-name-account", name = name, account = account),
            None => name,
        }
    }

    /// When `l`, one of `row`'s limits, was read (unix ms), where that's known: with the plan's
    /// others, or said since by a turn as it ran.
    fn limit_read_at(&self, row: &UsageRow, l: &UsageLimit) -> Option<i64> {
        let login = super::limits::login_key(&row.agent, row.account.as_deref());
        let kept = match &row.account {
            Some(id) => self.accounts.cached.get(id),
            None => self.usage_cached.get(&row.agent.key()),
        };
        let read = [
            self.limits_read_at.get(&login).copied(),
            // Shown again from an earlier run, as no answer came in this one.
            kept.filter(|s| s.limits.contains(l)).map(|s| s.read_at),
            (self.windows_said_at.get(&(login, l.label.clone()))).copied(),
        ];
        row.as_of.or(read.into_iter().flatten().max())
    }

    /// What `agent` last said of its plan, on the card or not.
    fn usage_reading(&self, agent: &AgentId) -> Option<UsageRow> {
        let key = agent.key();
        if let Some(st) = self.usage_status(&key) {
            return Some(UsageRow::of_status(agent.clone(), st, None));
        }
        self.usage_cached
            .get(&key)
            .map(|s| UsageRow::of_snapshot(agent.clone(), s, self.now(), None))
    }

    pub fn usage_rows(&self) -> Vec<UsageRow> {
        let now = self.now();
        self.usage_shown()
            .into_iter()
            .map(|agent| {
                let key = agent.key();
                let today = self.usage_today.get(&key).filter(|(n, _)| *n > 0).cloned();
                if let Some(st) = self.usage_status(&key) {
                    return UsageRow::of_status(agent, st, today);
                }
                match self.usage_cached.get(&key) {
                    Some(s) => UsageRow::of_snapshot(agent, s, now, today),
                    None => UsageRow::empty(agent, today),
                }
            })
            .collect()
    }

    /// The context card follows the composer's selection, including a pending switch.
    pub fn read_chosen_usage(&mut self, prefs: &Prefs, cx: &mut Context<Self>) {
        match prefs.account.as_deref() {
            Some(id) => self.fetch_account(id, false, cx),
            None => self.read_usage_for(prefs.agent.clone(), cx),
        }
    }

    /// Read the normal login's limits even when the Usage card hides the agent.
    pub fn read_usage_for(&mut self, agent: AgentId, cx: &mut Context<Self>) {
        if self.usage_readable(&agent) {
            self.fetch_usage(agent, false, cx);
        }
    }

    /// Whether `agent`'s usage can be read on its own (`fetch_usage`): Claude Code's and Codex's,
    /// or any agent's a test answers for. Devin's is read apart (`refresh_devin_usage`).
    fn usage_readable(&self, agent: &AgentId) -> bool {
        self.usage_fetch.is_some()
            || matches!(agent, AgentId::ClaudeCode | AgentId::Codex)
            || *agent == super::grok_agent()
    }

    /// Re-read account, plan, usage limits and commands from the installed vendor CLIs, each on
    /// its own and at once, off the main thread. Free: no prompt is sent. Each agent at most
    /// every 30 seconds, and only those the Usage card shows: the others' commands and models
    /// are read once, without their usage. Devin is asked on its own (`refresh_devin_usage`).
    pub fn refresh_usage(&mut self, cx: &mut Context<Self>) {
        self.read_usage(false, false, cx);
        if self.wants_grok_usage() {
            self.refresh_grok_usage(cx);
        }
    }

    /// Grok's plan is worth reading: the card shows it, or the thread in use is on it.
    fn wants_grok_usage(&self) -> bool {
        let grok = super::grok_agent();
        self.usage_shown().contains(&grok) || self.usage_in_use().0 == grok
    }

    /// `refresh_usage` now, however recently the agents on the card were read (`/usage`, a
    /// reset used).
    pub fn refresh_usage_now(&mut self, cx: &mut Context<Self>) {
        self.read_usage(true, false, cx);
    }

    /// The agents' commands changed (a skill added or turned off): read them all again, those
    /// the Usage card shows with their usage.
    pub fn refresh_commands(&mut self, cx: &mut Context<Self>) {
        self.read_usage(true, true, cx);
    }

    fn read_usage(&mut self, force: bool, commands: bool, cx: &mut Context<Self>) {
        let mut agents = vec![AgentId::ClaudeCode, AgentId::Codex];
        if self.usage_fetch.is_some() {
            let more: Vec<AgentId> = self
                .usage_providers()
                .into_iter()
                .filter(|a| !agents.contains(a) && *a != devin_agent())
                .collect();
            agents.extend(more);
        }
        let shown = self.usage_shown();
        for agent in agents {
            if shown.contains(&agent) {
                self.fetch_usage(agent, force, cx);
            } else {
                self.read_status(agent, false, commands, cx);
            }
        }
        self.read_accounts(force, cx);
    }

    /// Read `agent`'s usage, unless it was read in the last 30 seconds (or is being read) and
    /// `force` isn't set. Its answer lands when it comes, whatever the others are doing.
    pub(super) fn fetch_usage(&mut self, agent: AgentId, force: bool, cx: &mut Context<Self>) {
        // Grok's plan is a dashboard panel, read on Devin's cadence, not every 30 seconds.
        if agent == super::grok_agent() && self.usage_fetch.is_none() {
            if force {
                self.grok_status_at = 0;
            }
            self.refresh_grok_usage(cx);
            return;
        }
        self.read_status(agent, true, force, cx);
    }

    /// Read `agent`'s account again now, whatever was read a moment ago: it was signed in to
    /// (the terminal of its login ended, or is still open), so what it says about itself changed.
    pub(super) fn recheck_status(&mut self, agent: AgentId, cx: &mut Context<Self>) {
        let key = agent.key();
        self.commands_read.remove(&key);
        self.usage_fetched.remove(&key);
        let with_usage = self.usage_shown().contains(&agent);
        self.read_status(agent, with_usage, true, cx);
    }

    /// Read `agent`'s account, commands and models, and its usage if `with_usage`. Without it,
    /// once a run unless `force` is set.
    pub(super) fn read_status(
        &mut self,
        agent: AgentId,
        with_usage: bool,
        force: bool,
        cx: &mut Context<Self>,
    ) {
        let key = agent.key();
        let fetch: UsageFetch = match &self.usage_fetch {
            Some(f) => f.clone(),
            None if trek_core::paths::isolated() => return,
            None => Rc::new(read_agent),
        };
        let fresh = match with_usage {
            true => {
                self.usage_inflight.contains(&key)
                    || self.now() - self.usage_fetched.get(&key).copied().unwrap_or(0)
                        < read_every(&agent)
            }
            false => self.commands_read.contains(&key),
        };
        if !self.usage_readable(&agent) || (!force && fresh) {
            return;
        }
        // Not of a CLI being replaced: asked again once it's back (`agent_released`). Before any
        // agent is found (at launch), the ones that answered last time are asked straight away.
        let ready = match &self.usage_fetch {
            Some(_) => self.ready_agents().contains(&agent),
            None => {
                self.agent_ready(&agent)
                    || (self.agents.is_empty()
                        && self.usage_cached.contains_key(&key)
                        && !self.settings.disabled_agents.contains(&key))
            }
        };
        if !ready || self.agent_updating(&key) {
            return;
        }
        self.commands_read.insert(key.clone());
        if with_usage {
            self.usage_inflight.insert(key.clone());
            self.usage_loading = true;
        }
        let folder = self.current_cwd().unwrap_or_else(trek_core::paths::home);
        let asked = self.now();
        let turn = self.setup_turn(&folder);
        let rx = fetch(&agent, &folder, with_usage);
        let task = cx.spawn(async move |this, cx| {
            let mut res = rx
                .recv()
                .await
                .unwrap_or_else(|_| Err("the read was dropped".into()));
            let _ = this.update(cx, |this, cx| {
                // Its commands are from before the folder's setup changed: what's known since
                // stays, or is asked for.
                let old = agent == AgentId::ClaudeCode && this.setup_turn(&folder) != turn;
                let key = (agent.key(), folder.clone());
                let known = this.agent_commands.get(&key).cloned();
                let ask = old && known.is_none();
                if let Some(st) = res.as_mut().ok().filter(|_| old) {
                    st.commands = known.unwrap_or_default();
                }
                this.status_read(agent, folder, with_usage, res, asked, cx);
                if ask && this.agent_commands.remove(&key).is_some() {
                    this.fetch_claude_commands(key.1, cx);
                }
            });
        });
        self.keep(task);
        cx.notify();
    }

    /// `agent` said what its usage is (or failed to): the card, the limits Trek keeps to and the
    /// commands follow, and what it said is kept for the next launch. Read without its usage,
    /// only its account, commands and models follow: any usage read before stays as it was.
    fn status_read(
        &mut self,
        agent: AgentId,
        folder: PathBuf,
        with_usage: bool,
        res: Result<AgentStatus, String>,
        asked: i64,
        cx: &mut Context<Self>,
    ) {
        let key = agent.key();
        let now = self.now();
        let had_usage = self.usage_status(&key).is_some();
        match res {
            Ok(st) => {
                if agent == AgentId::Codex && !st.models.is_empty() {
                    self.codex_models = st.models.clone();
                }
                // Its commands include the folder's own (project commands, skills).
                self.agent_commands
                    .insert((key.clone(), folder), st.commands.clone());
                let (old, cached) = (self.agent_status.get(&key), self.usage_cached.get(&key));
                match with_last_limits(st, old, cached, now) {
                    Ok(late) => {
                        // What's kept is the login's before it: gone, or the next late answer
                        // would take it for its own.
                        if old.is_some_and(|o| other_login(o, &late)) {
                            self.usage_cached.remove(&key);
                            self.keep_snapshot(&key, Snapshot::of(&late, now), cx);
                        }
                        self.agent_status.insert(key.clone(), late);
                    }
                    // Not when another reading, asked for later, got here first.
                    Err(st) if with_usage && !self.read_since(&agent, None, asked) => {
                        self.keep_snapshot(&key, Snapshot::of(&st, now), cx);
                        self.agent_status.insert(key.clone(), st);
                        self.limits_read(&agent, None, asked, cx);
                    }
                    Err(st) => match self.agent_status.get_mut(&key).filter(|_| had_usage) {
                        Some(old) => {
                            *old = AgentStatus {
                                limits: std::mem::take(&mut old.limits),
                                resets: std::mem::take(&mut old.resets),
                                note: old.note.take(),
                                ..st
                            }
                        }
                        None => {
                            self.agent_status.insert(key.clone(), st);
                        }
                    },
                }
            }
            Err(e) => {
                tracing::warn!("usage of {key}: {e}");
                let st = self.agent_status.entry(key.clone()).or_default();
                st.error = Some(usage_failure(&e));
            }
        }
        if !with_usage {
            if !had_usage {
                self.usage_unread.insert(key);
            }
            cx.notify();
            return;
        }
        self.usage_unread.remove(&key);
        self.usage_inflight.remove(&key);
        self.usage_fetched.insert(key, now);
        if self.usage_inflight.is_empty() {
            self.usage_loading = false;
            self.status_fetched_at = now;
        }
        self.fill_unknown_resets(cx);
        self.wrap_up_where_due(&agent, cx);
        cx.notify();
    }

    /// Keep what `key`'s agent said of its plan for the next launch (written off the main thread).
    pub(super) fn keep_snapshot(&mut self, key: &str, snapshot: Snapshot, cx: &mut Context<Self>) {
        if snapshot.plan.is_none() && snapshot.limits.is_empty() && snapshot.note.is_none() {
            return;
        }
        self.usage_cached.insert(key.to_string(), snapshot);
        let (path, data) = (
            snapshots_file(),
            serde_json::to_vec(&self.usage_cached).unwrap_or_default(),
        );
        cx.background_executor()
            .spawn(async move {
                if let Err(e) = std::fs::write(&path, data) {
                    tracing::warn!("keep usage: {e}");
                }
            })
            .detach();
    }

    /// A turn on `agent` ended: what it used shows on the card shortly. Its plan's usage is read
    /// again while the card shows it (at most every 30 seconds; Devin's and Grok's, at most
    /// every ten minutes). Grok is also read when it isn't on the card, because the footer
    /// follows the model in use. Today's tokens are summed again.
    pub(super) fn usage_after_turn(&mut self, agent: &AgentId, cx: &mut Context<Self>) {
        if self.usage_shown().contains(agent) {
            if *agent == devin_agent() {
                self.refresh_devin_usage(cx);
            } else if *agent == super::grok_agent() {
                self.refresh_grok_usage(cx);
            } else {
                self.fetch_usage(agent.clone(), false, cx);
            }
            self.read_accounts_of(agent, cx);
        } else if *agent == super::grok_agent() {
            self.refresh_grok_usage(cx);
        }
        self.refresh_usage_today(cx);
    }

    /// Sum the tokens Trek recorded for each agent today, off the main thread. One sum at a
    /// time; asked again while one runs, it runs once more after.
    pub fn refresh_usage_today(&mut self, cx: &mut Context<Self>) {
        if self.usage_today_reading {
            self.usage_today_again = true;
            return;
        }
        self.usage_today_reading = true;
        let store = self.store.clone();
        let one_grok_build = self.one_grok_build();
        let since = Range::Today.window(&chrono::Local::now()).start;
        let work = cx.background_executor().spawn(async move {
            let rows = store.usage_since_by_agent(since).unwrap_or_else(|e| {
                tracing::warn!("usage today: {e:#}");
                vec![]
            });
            let mut by: HashMap<String, (u64, Spend)> = HashMap::new();
            for r in &rows {
                let key = match r.agent.key() {
                    k if one_grok_build && k == super::renamed::OLD => super::grok_agent().key(),
                    k => k,
                };
                let (n, spend) = by.entry(key).or_default();
                *n += r.tokens.total();
                spend.add(&r.agent, r.model.as_deref(), &r.tokens, r.cost, r.at);
            }
            by
        });
        let task = cx.spawn(async move |this, cx| {
            let by = work.await;
            let _ = this.update(cx, |this, cx| {
                this.usage_today = by;
                this.usage_today_reading = false;
                if std::mem::take(&mut this.usage_today_again) {
                    this.refresh_usage_today(cx);
                }
                cx.notify();
            });
        });
        self.keep(task);
    }
}
