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
use std::collections::{BTreeMap, HashMap};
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

/// How long a login is left alone after its usage didn't come `missed` times in a row, where it's
/// read at most every `every`: twice as long after each miss from the second on, up to eight times.
/// Never sooner than without a miss.
pub(super) fn wait_after(every: i64, missed: u32) -> i64 {
    every << missed.saturating_sub(1).min(3)
}

/// A reading this recent is shown plainly: the card's agents are read every five minutes, so one
/// that didn't come, and the next, change nothing anyone has to know. Older, it says when it's from.
const PLAIN_MS: i64 = 10 * 60_000;
/// Numbers older than this, that couldn't be read again, come with a warning: in an hour an even
/// pace uses up a fifth of the shortest window (5 hours), so what's left may be far off.
const OLD_MS: i64 = 60 * 60_000;
/// How many reads in a row have failed by the time that's said: after sleep or at launch the
/// numbers are old already, and the first read may come before the network is back.
const WARN_MISSES: u32 = 2;
/// Limits read this close together are of one age.
const SAME_MS: i64 = 60_000;

/// What the card says over numbers from `at` that couldn't be read again.
fn old_reading(at: i64) -> Said {
    match crate::time::since(at) {
        crate::time::Since::On(date) => said!("usage-old-reading-on", date = date),
        since => said!("usage-old-reading", time = since.said()),
    }
}

/// When a limit was read, as the cards say it: "As of 3h ago".
pub fn as_of(at: i64) -> Said {
    match crate::time::since(at) {
        crate::time::Since::Now => said!("usage-as-of-now"),
        crate::time::Since::Ago(time) => said!("usage-as-of-ago", time = time),
        crate::time::Since::On(date) => said!("usage-as-of", date = date),
    }
}

/// Why a login's usage didn't come, for the log: in fixed words, as the agent's own may name the
/// account or its folder.
fn why_missed(raw: &str) -> &'static str {
    let lower = raw.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| lower.contains(w));
    if raw == trek_agents::USAGE_LATE {
        "no limits in time"
    } else if sign_in_problem(raw) {
        "not signed in"
    } else if has(&["in time", "timed out"]) {
        "no answer in time"
    } else if has(&["exited", "dropped"]) {
        "it stopped before it answered"
    } else if has(&["installed", "start"]) {
        "it couldn't be started"
    } else {
        "an error"
    }
}

/// Whether `raw`, why an agent's usage couldn't be read, is that it's not signed in.
fn sign_in_problem(raw: &str) -> bool {
    // (`devin auth status` is what was asked, not what went wrong.)
    let lower = raw.to_lowercase().replace("auth status", "");
    [
        "signed in",
        "log in",
        "login",
        "sign in",
        "unauthorized",
        "auth",
    ]
    .iter()
    .any(|w| lower.contains(w))
}

/// What the Usage card says when reading an agent's usage failed: a sentence, with the error
/// itself in the log. A sign-in problem says so; anything else says it will be tried again.
pub fn usage_failure(raw: &str) -> Said {
    if sign_in_problem(raw) {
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
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    pub read_at: i64,
    #[serde(default)]
    pub plan: Option<String>,
    #[serde(default)]
    pub limits: Vec<UsageLimit>,
    #[serde(default, serialize_with = "super::carry::in_english")]
    pub note: Option<Said>,
    /// When the limits that weren't in the reading at `read_at` were last read, by label.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub older: BTreeMap<String, i64>,
    /// Whose it is, as a digest (`login_digest`): enough to tell another login's, and no name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub login: Option<String>,
}

/// The same for the same account, and not its name.
fn login_digest(account: &str) -> String {
    use sha2::Digest as _;
    let digest = sha2::Sha256::digest(account.as_bytes());
    digest[..8].iter().map(|b| format!("{b:02x}")).collect()
}

impl Snapshot {
    pub(super) fn of(status: &AgentStatus, read_at: i64) -> Snapshot {
        Snapshot {
            read_at,
            plan: status.plan.clone(),
            limits: status.limits.clone(),
            note: status.note.clone(),
            older: BTreeMap::new(),
            login: status.account.as_deref().map(login_digest),
        }
    }

    /// When the limit called `label` was read, if it's one of these.
    fn time_of(&self, label: &str) -> Option<i64> {
        let time = self.older.get(label).copied().unwrap_or(self.read_at);
        self.limits.iter().any(|l| l.label == label).then_some(time)
    }

    /// Whether it's of the login `st` is of. One kept before it said so goes by the plan.
    fn is_of(&self, st: &AgentStatus) -> bool {
        match &self.login {
            Some(login) => {
                st.account.as_deref().map(login_digest).as_ref() == Some(login)
                    && same_plan(&self.plan, &st.plan)
            }
            None => self.plan == st.plan,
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

/// One account may be on two plans (its own, and a seat in a team), each with limits of its own.
fn same_plan(a: &Option<String>, b: &Option<String>) -> bool {
    a.is_none() || b.is_none() || a == b
}

/// The plan `st`'s login last said it's on, in this run (`old`) or as kept from an earlier one. An
/// answer that doesn't say is still of that one: taken as of any plan, it'd give the limits it joins
/// to the next plan the account moves to.
fn last_plan(
    st: &AgentStatus,
    old: Option<&AgentStatus>,
    cached: Option<&Snapshot>,
) -> Option<String> {
    st.account.as_ref()?;
    if old.is_some_and(|o| other_login(o, st)) {
        return None;
    }
    let old = old.filter(|o| o.account == st.account);
    (old.and_then(|o| o.plan.clone())).or_else(|| cached.filter(|c| c.is_of(st))?.plan.clone())
}

/// Why `st` has nothing of the login it's of, not even whose it is: it was asked, and didn't get as
/// far. That says nothing of a change of login.
fn nameless(st: &AgentStatus) -> Option<&Said> {
    let error = st.error.as_ref()?;
    let silent = !st.logged_in && st.account.is_none() && st.limits.is_empty();
    (silent && !sign_in_problem(error)).then_some(error)
}

/// How much of a plan's limits an answer had.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Came {
    /// All of them: one it doesn't have is gone.
    All,
    /// Only some (`AgentStatus::partial`).
    Some,
    /// None, though there may be some: it came too late, or with an error.
    Nothing,
}

/// An answer, with the limits it left out as its login last gave them (`with_last_limits`).
#[derive(Debug)]
pub(super) struct Joined {
    pub status: AgentStatus,
    pub came: Came,
    /// What's kept from now on. `None`: what was.
    pub keep: Option<Snapshot>,
}

/// `st`, and the limits its login gave last where this answer left them out: a limit goes once an
/// answer with all of them doesn't have it, not because one didn't come or came without its list.
/// They're `old`'s, of the same account, or before any reading of this run `cached`'s, and each
/// keeps the time it was read: this answer's is `asked`, as it may be older than what came since.
pub(super) fn with_last_limits(
    mut st: AgentStatus,
    old: Option<&AgentStatus>,
    cached: Option<&Snapshot>,
    asked: i64,
    now: i64,
) -> Joined {
    let came = match (st.limits.is_empty(), &st.error) {
        (true, Some(_)) => Came::Nothing,
        _ if st.partial => Came::Some,
        _ => Came::All,
    };
    // (One that has no limits and doesn't say why may be on no plan any more.)
    if st.plan.is_none() && !(came == Came::All && st.limits.is_empty()) {
        st.plan = last_plan(&st, old, cached);
    }
    if came == Came::All {
        let keep = Some(Snapshot::of(&st, asked));
        return Joined {
            status: st,
            came,
            keep,
        };
    }
    let another = old.is_some_and(|o| other_login(o, &st));
    // What's kept is another login's, or its plan's before: not this one's at the next launch.
    let theirs = another
        || cached.is_some_and(|c| {
            let named = c.login.is_some() && st.account.is_some();
            !same_plan(&c.plan, &st.plan) || (named && !c.is_of(&st))
        });
    let cached = cached.filter(|c| !another && c.is_of(&st));
    let old = old.filter(|o| {
        !o.limits.is_empty() && o.account == st.account && same_plan(&o.plan, &st.plan)
    });
    let (last, note) = match (old, cached) {
        (Some(o), _) => (&o.limits[..], &o.note),
        (None, Some(c)) => (&c.limits[..], &c.note),
        (None, None) => (&[][..], &None),
    };
    let time = |l: &UsageLimit| cached.map_or(asked, |c| c.time_of(&l.label).unwrap_or(c.read_at));
    // In the order they had, each as it's now said, then any that's new.
    let said = |label: &str| st.limits.iter().find(|l| l.label == label);
    let kept: Vec<_> = last.iter().filter(|l| said(&l.label).is_none()).collect();
    let mut limits: Vec<UsageLimit> = (last.iter())
        .map(|l| said(&l.label).unwrap_or(l).clone())
        .collect();
    let new = |l: &&UsageLimit| !last.iter().any(|o| o.label == l.label);
    limits.extend(st.limits.iter().filter(new).cloned());
    let keep = match came {
        Came::Nothing => theirs.then(|| Snapshot::of(&st, asked)),
        _ => Some(Snapshot {
            limits: limits.clone(),
            older: kept.iter().map(|l| (l.label.clone(), time(l))).collect(),
            ..Snapshot::of(&st, asked)
        }),
    };
    // Said of the numbers only once they're old (`Workspace::aged`), but for what the user can put
    // right.
    let error = match st.error.clone() {
        Some(e) if sign_in_problem(&e) => Some(e),
        Some(e) if limits.is_empty() && *e == *trek_agents::USAGE_LATE => Some(said!("usage-late")),
        e => e.filter(|_| limits.is_empty()),
    };
    let status = AgentStatus {
        limits: read_before(&limits, now),
        resets: old.map(|o| o.resets.clone()).unwrap_or_default(),
        note: st.note.clone().or_else(|| note.clone()),
        error,
        ..st
    };
    Joined { status, came, keep }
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

    fn fable(percent: f32) -> UsageLimit {
        UsageLimit {
            label: "Weekly · Fable".into(),
            ..weekly(percent, Some(1_000))
        }
    }

    #[test]
    fn limits_that_dont_come_are_the_last_ones_of_the_same_login() {
        let late = || said("a@example.com", vec![]);
        let old = said("a@example.com", vec![weekly(40., Some(10))]);
        let kept = with_last_limits(late(), Some(&old), None, 5, 5);
        assert_eq!((kept.came, &kept.keep), (Came::Nothing, &None));
        assert_eq!(kept.status.limits, old.limits);
        assert_eq!(kept.status.error, None, "how old they are says the rest");
        let reset = with_last_limits(late(), Some(&old), None, 10, 10).status;
        assert_eq!(reset.limits, [weekly(0., None)], "reset since");

        let other = said("b@example.com", vec![weekly(40., None)]);
        let none = with_last_limits(late(), Some(&other), None, 5, 5);
        assert!(
            none.status.limits.is_empty(),
            "another account's aren't its"
        );
        assert!(none.status.error.is_some());
        assert!(none.keep.is_some_and(|s| s.limits.is_empty()));

        let mut cached = Snapshot::of(&old, 1);
        let none = with_last_limits(late(), Some(&other), Some(&cached), 5, 5).status;
        assert!(none.limits.is_empty(), "nor what was kept of it");

        // Nothing read in this run: what an earlier one kept, of the same login.
        let kept = with_last_limits(late(), None, Some(&cached), 5, 5).status;
        assert_eq!(kept.limits, old.limits);
        let b = said("b@example.com", vec![]);
        let none = with_last_limits(b.clone(), None, Some(&cached), 5, 5).status;
        assert!(none.limits.is_empty(), "another's, on the same plan");
        // One account with two plans (its own, and a seat in a team): each its own limits.
        let team = AgentStatus {
            plan: Some("Claude Team".into()),
            ..late()
        };
        cached.plan = Some("Claude Max".into());
        for old in [
            None,
            Some(AgentStatus {
                plan: cached.plan.clone(),
                ..old.clone()
            }),
        ] {
            let none = with_last_limits(team.clone(), old.as_ref(), Some(&cached), 5, 5);
            assert!(none.status.limits.is_empty(), "another plan's");
            assert!(none.keep.is_some_and(|s| s.limits.is_empty()), "nor kept");
        }
        cached.plan = old.plan.clone();
        // One kept before it said whose it was goes by its plan.
        cached.login = None;
        let kept = with_last_limits(late(), None, Some(&cached), 5, 5).status;
        assert_eq!(kept.limits, old.limits);
        cached.plan = Some("Another plan".into());
        let none = with_last_limits(late(), None, Some(&cached), 5, 5).status;
        assert!(none.limits.is_empty());

        let all = with_last_limits(old.clone(), Some(&other), None, 5, 5);
        assert_eq!((all.came, all.status), (Came::All, old));
    }

    #[test]
    fn a_limit_an_answer_left_out_stays_with_its_time() {
        let full = said("a@example.com", vec![weekly(40., None), fable(12.)]);
        let first = with_last_limits(full, None, None, 100, 100);
        let some = |percent| AgentStatus {
            partial: true,
            ..said("a@example.com", vec![weekly(percent, None)])
        };
        let cached = first.keep.expect("kept");
        let second = with_last_limits(some(45.), Some(&first.status), Some(&cached), 200, 200);
        assert_eq!(second.came, Came::Some);
        assert_eq!(second.status.limits, [weekly(45., None), fable(12.)]);
        let cached = second.keep.expect("kept");
        let times = |s: &Snapshot| (s.time_of("Weekly limit"), s.time_of("Weekly · Fable"));
        assert_eq!(times(&cached), (Some(200), Some(100)));
        // And after a launch, from what was kept: still from when it was read.
        let text = serde_json::to_string(&cached).unwrap();
        assert!(!text.contains("example.com"), "{text}");
        let cached: Snapshot = serde_json::from_str(&text).unwrap();
        let third = with_last_limits(some(50.), None, Some(&cached), 300, 300);
        assert_eq!(times(third.keep.as_ref().unwrap()), (Some(300), Some(100)));

        // Another login's answer has none of it.
        let other = AgentStatus {
            partial: true,
            ..said("b@example.com", vec![weekly(5., None)])
        };
        for old in [None, Some(&second.status)] {
            let theirs = with_last_limits(other.clone(), old, Some(&cached), 300, 300);
            assert_eq!(theirs.status.limits, [weekly(5., None)]);
            assert_eq!(theirs.keep.unwrap().limits, [weekly(5., None)]);
        }

        // An answer with all of them that doesn't have it: it's gone.
        let all = said("a@example.com", vec![weekly(50., None)]);
        let gone = with_last_limits(all, Some(&third.status), Some(&cached), 400, 400);
        assert_eq!(gone.status.limits, [weekly(50., None)]);
        assert_eq!(times(&gone.keep.unwrap()), (Some(400), None));
    }

    #[test]
    fn why_a_read_failed_is_told_apart_from_not_being_signed_in() {
        assert!(!sign_in_problem("devin auth status failed"));
        for said in [
            "Please log in",
            "OAuth token has expired",
            "authentication_error",
        ] {
            assert!(sign_in_problem(said), "{said}");
        }
        let said = "claude exited: me@example.com has no seat";
        assert_eq!(why_missed(said), "it stopped before it answered");
    }

    #[test]
    fn misses_are_asked_again_later_and_never_sooner() {
        let waits: Vec<i64> = (0..7).map(|n| wait_after(2, n)).collect();
        assert_eq!(waits, [2, 2, 4, 8, 16, 16, 16]);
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
    /// When the oldest of its limits was read (unix ms), where that's worth saying: not lately, or
    /// in an earlier run.
    pub as_of: Option<i64>,
    /// Where some limits were read well before the others: those not read lately, and when. Each
    /// says so itself.
    pub older: Vec<(String, i64)>,
    /// `error` is that its numbers, from this time, are old and couldn't be read again.
    pub old: Option<i64>,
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
            older: vec![],
            old: None,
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
            older: vec![],
            old: None,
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
            older: vec![],
            old: None,
            today,
            account: None,
        }
    }
}

impl UsageRow {
    /// When the limit called `label` was read, where it's well before the row's others.
    pub fn older_than_the_rest(&self, label: &str) -> Option<i64> {
        (self.older.iter()).find_map(|(l, at)| (l == label).then_some(*at))
    }

    /// When the row's limits were read, where all of them are of one age and it's worth saying.
    pub fn all_as_of(&self) -> Option<i64> {
        self.as_of.filter(|_| self.older.is_empty())
    }

    /// When the limit called `label` was read, where that's worth saying, for a place that shows no
    /// warning over the row.
    pub fn limit_as_of(&self, label: &str) -> Option<i64> {
        self.older_than_the_rest(label)
            .or(self.all_as_of())
            .or(self.old)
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
        let model = model
            .or_else(|| self.default_model_for(&agent).map(|m| m.id))
            .unwrap_or_default();
        let focus = self.focus_row(agent.clone(), Some(model.clone()), account.as_deref());
        let row = match focus {
            Some(row) if row.agent == agent && row.account == account => {
                self.with_limits_met(row, Some(&model), now)
            }
            // Nothing read of the plan in use: what's known of it is the limits met on it. Without
            // any, another login's or agent's, with nothing known of the one in use.
            other => {
                let mut own = UsageRow::empty(agent.clone(), None);
                own.account = account;
                let own = self.with_limits_met(own, Some(&model), now);
                if own.limits.is_empty() {
                    let other = other?;
                    let same_agent = other.agent == agent;
                    self.with_limits_met(other, same_agent.then_some(&model), now)
                } else {
                    own
                }
            }
        };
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

    /// `row` for the sentence about its plan: without what Trek can't name, and with the limits
    /// threads met on it used up, whatever its last reading says of them: that's from before, and
    /// a newer one that shows room takes them off the list (`limits_met`). One that left the limit
    /// out is no newer word on it (`limits_since`). A model's own counts while that's the `model`
    /// in use; `None`: another agent's plan, of which the account's own limits count.
    fn with_limits_met(&self, mut row: UsageRow, model: Option<&String>, now: i64) -> UsageRow {
        use trek_agents::limits::{is_about, model_of};
        (row.limits).retain(|l| {
            !l.label.contains("(scoped)") && (model.is_some() || model_of(l).is_none())
        });
        let model = model.map(|m| m.to_lowercase()).unwrap_or_default();
        // Threads that met the same one may have been told different times: the latest counts.
        // (Those that named no window may be of different ones.)
        let mut all = self.limits_met(&row.agent, row.account.as_deref(), now);
        all.sort_by_key(|(_, resets_at)| *resets_at);
        let mut met: Vec<(LimitScope, Option<i64>)> = vec![];
        for (scope, resets_at) in all {
            met.retain(|(s, _)| *s != scope || scope == LimitScope::Other);
            met.push((scope, resets_at));
        }
        for (scope, resets_at) in met {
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
        row
    }

    /// Of the plans on the card other than `than`'s, the one with the most left in its fullest
    /// limit, if that's more than `left`: its name, and how much. Only those that can be used now,
    /// with a reading that isn't old.
    fn most_room(&self, than: &UsageRow, left: f32) -> Option<(String, f32)> {
        let now = self.now();
        let ready = self.ready_agents_found();
        let counts = |l: &&UsageLimit| {
            trek_agents::limits::model_of(l).is_none() && !l.label.contains("(scoped)")
        };
        let room = |row: &UsageRow| {
            // The oldest of the figures that count; none where one's of unknown age.
            let read_at = (row.limits.iter())
                .filter(counts)
                .map(|l| self.limit_read_at(row, l))
                .min()
                .flatten()?;
            let usable = ready.contains(&row.agent)
                && (&row.agent, &row.account) != (&than.agent, &than.account)
                && now - read_at <= trek_agents::limits::PACE_READING_MS
                && !self.met_a_limit(&row.agent, row.account.as_deref(), now);
            row.limits
                .iter()
                .filter(|l| usable && counts(l) && l.percent.is_finite())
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

    /// What's kept of `row`'s login.
    pub(super) fn kept_of(&self, agent: &AgentId, account: Option<&str>) -> Option<&Snapshot> {
        match account {
            Some(id) => self.accounts.cached.get(id),
            None => self.usage_cached.get(&agent.key()),
        }
    }

    /// When `l`, one of `row`'s limits, was read (unix ms), where that's known: with the plan's
    /// others, before them (an answer since left it out), or said since by a turn as it ran.
    fn limit_read_at(&self, row: &UsageRow, l: &UsageLimit) -> Option<i64> {
        let account = row.account.as_deref();
        let login = super::limits::login_key(&row.agent, account);
        let read = (self.kept_of(&row.agent, account))
            .and_then(|s| s.time_of(&l.label))
            .or_else(|| self.limits_read_at.get(&login).copied());
        let said = self.windows_said_at.get(&(login, l.label.clone())).copied();
        read.max(said)
    }

    /// `row` with what the age of its numbers says. Lately read: nothing. A while ago: when. So
    /// long ago that they may be far off, and not for want of asking: a warning.
    pub(super) fn aged(&self, mut row: UsageRow) -> UsageRow {
        let now = self.now();
        let times: Vec<(String, i64)> = (row.limits.iter())
            .filter_map(|l| Some((l.label.clone(), self.limit_read_at(&row, l)?)))
            .collect();
        row.limits = read_before(&row.limits, now);
        let ages = || times.iter().map(|(_, at)| *at);
        let (Some(oldest), Some(newest)) = (ages().min(), ages().max()) else {
            return row;
        };
        let told = |at: i64| now - at > PLAIN_MS;
        if row.as_of.is_some() || told(oldest) {
            row.as_of = Some(oldest);
        }
        let login = super::limits::login_key(&row.agent, row.account.as_deref());
        let missed = self.usage_missed.get(&login).copied().unwrap_or(0);
        if missed >= WARN_MISSES && row.error.is_none() && now - newest > OLD_MS {
            row.error = Some(old_reading(newest));
            row.old = Some(newest);
            row.as_of = None;
        }
        // (The warning says how old the newest are.)
        if told(oldest) && newest - oldest > SAME_MS {
            row.older = (times.into_iter())
                .filter(|(_, at)| told(*at) && (row.old.is_none() || newest - at > SAME_MS))
                .collect();
        }
        row
    }

    /// Take in what `account` of `agent` (`None`: its normal login) said of its usage, over what it
    /// said before (`with_last_limits`), and keep it for the next launch. Says how much of its
    /// limits came: with nothing, there's no news to act on. It was asked for at `asked`.
    pub(super) fn take_usage(
        &mut self,
        agent: &AgentId,
        account: Option<&str>,
        st: AgentStatus,
        asked: i64,
        cx: &mut Context<Self>,
    ) -> Came {
        if let Some(why) = nameless(&st).cloned() {
            if !self.missed_with_limits(agent, account, &why) {
                match self.status_on_mut(agent, account) {
                    Some(old) if old.account.is_some() => old.error = Some(why),
                    _ => self.set_status_on(agent, account, st),
                }
            }
            return Came::Nothing;
        }
        let why = st.error.clone();
        let now = self.now();
        let (old, kept) = (self.status_on(agent, account), self.kept_of(agent, account));
        let Joined { status, came, keep } = with_last_limits(st, old, kept, asked, now);
        if let Some(keep) = keep {
            match account {
                Some(id) => self.keep_account_snapshot(id, keep, cx),
                None => self.keep_snapshot(&agent.key(), keep, cx),
            }
        }
        self.set_status_on(agent, account, status);
        match came {
            Came::Nothing => self.note_missed(agent, account, why.as_deref().unwrap_or_default()),
            _ => {
                let login = super::limits::login_key(agent, account);
                self.usage_missed.remove(&login);
            }
        }
        came
    }

    /// Nothing read of `agent`'s normal login, in this run or before: for a demo to start from.
    #[cfg(feature = "shots")]
    pub(crate) fn usage_unknown(&mut self, agent: &AgentId) {
        let login = super::limits::login_key(agent, None);
        self.agent_status.remove(&agent.key());
        self.usage_cached.remove(&agent.key());
        self.limits_read_at.remove(&login);
        self.windows_said_at.retain(|(of, _), _| *of != login);
        self.usage_missed.remove(&login);
    }

    /// `take_usage` of an answer a demo made up.
    #[cfg(feature = "shots")]
    pub(crate) fn usage_answered(
        &mut self,
        agent: &AgentId,
        st: AgentStatus,
        cx: &mut Context<Self>,
    ) {
        let asked = self.now();
        self.take_usage(agent, None, st, asked, cx);
    }

    /// The usage of `account` of `agent` didn't come, for `why`: asked again later each time.
    fn note_missed(&mut self, agent: &AgentId, account: Option<&str>, why: &str) {
        let login = super::limits::login_key(agent, account);
        let n = self.usage_missed.entry(login).or_default();
        *n += 1;
        let of = account.map_or("", |_| " (an added account)");
        tracing::warn!(
            "plan usage of {}{of} didn't come: {} ({n} in a row)",
            agent.key(),
            why_missed(why)
        );
    }

    /// Reading the usage of `account` of `agent` failed with no word of whose it is: its last
    /// limits stay, as its own or from an earlier run. False with none to show, or not signed in:
    /// that has to be said.
    pub(super) fn missed_with_limits(
        &mut self,
        agent: &AgentId,
        account: Option<&str>,
        why: &str,
    ) -> bool {
        self.note_missed(agent, account, why);
        if sign_in_problem(why) {
            return false;
        }
        let now = self.now();
        let kept = self.kept_of(agent, account).cloned();
        let kept = kept.filter(|k| !k.limits.is_empty());
        match (self.status_on_mut(agent, account), kept) {
            (Some(st), _) if !st.limits.is_empty() => true,
            (Some(st), Some(kept)) if kept.is_of(st) => {
                st.limits = read_before(&kept.limits, now);
                true
            }
            (Some(_), _) | (None, None) => false,
            // The row is what was kept.
            (None, Some(_)) => true,
        }
    }

    /// How long until `account` of `agent` may be read again, where `every` is how often it is.
    pub(super) fn usage_wait(&self, agent: &AgentId, account: Option<&str>, every: i64) -> i64 {
        let login = super::limits::login_key(agent, account);
        wait_after(every, self.usage_missed.get(&login).copied().unwrap_or(0))
    }

    /// What `account` of `agent` (`None`: its normal login) said of its plan in this run, on the
    /// card or not, with its age: for the places other than the card that show limits.
    pub fn usage_row_on(&self, agent: &AgentId, account: Option<&str>) -> Option<UsageRow> {
        let st = match account {
            Some(_) => self.status_on(agent, account),
            None => self.usage_status(&agent.key()),
        }?;
        let mut row = UsageRow::of_status(agent.clone(), st, None);
        row.account = account.map(String::from);
        Some(self.aged(row))
    }

    /// The plans of the agents the Usage card shows, those that said their limits in this run.
    pub fn plan_rows(&self) -> Vec<UsageRow> {
        let mut agents = self.usage_shown();
        agents.sort_by_key(AgentId::key);
        (agents.iter())
            .filter_map(|a| self.usage_row_on(a, None))
            .filter(|row| !row.limits.is_empty())
            .collect()
    }

    /// What `agent` last said of its plan, on the card or not.
    fn usage_reading(&self, agent: &AgentId) -> Option<UsageRow> {
        self.usage_row_on(agent, None).or_else(|| {
            (self.usage_cached.get(&agent.key()))
                .map(|s| self.aged(UsageRow::of_snapshot(agent.clone(), s, self.now(), None)))
        })
    }

    pub fn usage_rows(&self) -> Vec<UsageRow> {
        let now = self.now();
        self.usage_shown()
            .into_iter()
            .map(|agent| {
                let key = agent.key();
                let today = self.usage_today.get(&key).filter(|(n, _)| *n > 0).cloned();
                if let Some(st) = self.usage_status(&key) {
                    return self.aged(UsageRow::of_status(agent, st, today));
                }
                match self.usage_cached.get(&key) {
                    Some(s) => self.aged(UsageRow::of_snapshot(agent, s, now, today)),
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

    /// `refresh_usage`, if the usage wasn't read for a while (`usage_every`), nor asked for here:
    /// a login that is asked less often for its misses makes no one else's read more often.
    pub fn refresh_usage_when_due(&mut self, cx: &mut Context<Self>) {
        let now = self.now();
        if now - self.status_fetched_at.max(self.usage_asked_at) > self.usage_every() {
            self.usage_asked_at = now;
            self.refresh_usage(cx);
        }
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
                        < self.usage_wait(&agent, None, read_every(&agent))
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
        let mut had_usage = self.usage_status(&key).is_some();
        if let Err(e) = &res {
            tracing::warn!("usage of {key}: {e}");
        }
        // No word of anything (it didn't start in time): as no answer at all.
        let res = res.and_then(|st| match nameless(&st) {
            Some(e) if st.commands.is_empty() && st.models.is_empty() => Err(e.to_string()),
            _ => Ok(st),
        });
        match res {
            Ok(st) => {
                if agent == AgentId::Codex && !st.models.is_empty() {
                    self.codex_models = st.models.clone();
                }
                // Its commands include the folder's own (project commands, skills).
                self.agent_commands
                    .insert((key.clone(), folder), st.commands.clone());
                // Read without its usage, it's another login's now: nothing of the last one's stays.
                let old = self.agent_status.get(&key);
                let another = nameless(&st).is_none()
                    && old.is_some_and(|o| other_login(o, &st) || !same_plan(&o.plan, &st.plan));
                if !with_usage && another {
                    self.forget_snapshot(&key, cx);
                    had_usage = false;
                }
                // Not when another reading, asked for later, got here first.
                if with_usage && !self.read_since(&agent, None, asked) {
                    if self.take_usage(&agent, None, st, asked, cx) != Came::Nothing {
                        self.limits_read(&agent, None, asked, cx);
                    }
                } else if let Some(old) = self.agent_status.get_mut(&key).filter(|_| had_usage) {
                    let st = match nameless(&st) {
                        Some(_) => AgentStatus {
                            logged_in: old.logged_in,
                            account: old.account.take(),
                            plan: old.plan.take(),
                            ..st
                        },
                        None if !old.limits.is_empty() => AgentStatus {
                            plan: (st.plan.clone()).or_else(|| last_plan(&st, Some(&*old), None)),
                            ..st
                        },
                        None => st,
                    };
                    *old = AgentStatus {
                        limits: std::mem::take(&mut old.limits),
                        resets: std::mem::take(&mut old.resets),
                        note: old.note.take(),
                        // (What went wrong with an older read says nothing of the newer one.)
                        error: match with_usage {
                            true => old.error.take(),
                            false => st.error,
                        },
                        ..st
                    };
                } else {
                    self.agent_status.insert(key.clone(), st);
                }
            }
            Err(e) => {
                if !with_usage || !self.missed_with_limits(&agent, None, &e) {
                    let st = self.agent_status.entry(key.clone()).or_default();
                    st.error = Some(usage_failure(&e));
                }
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
        // One with nothing in it isn't kept, and what's there may be another login's.
        if snapshot.plan.is_none() && snapshot.limits.is_empty() && snapshot.note.is_none() {
            self.forget_snapshot(key, cx);
            return;
        }
        self.usage_cached.insert(key.to_string(), snapshot);
        self.save_snapshots(cx);
    }

    /// What's kept of `key`'s agent is another login's now: gone, from the file too.
    fn forget_snapshot(&mut self, key: &str, cx: &mut Context<Self>) {
        if self.usage_cached.remove(key).is_some() {
            self.save_snapshots(cx);
        }
    }

    fn save_snapshots(&mut self, cx: &mut Context<Self>) {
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
