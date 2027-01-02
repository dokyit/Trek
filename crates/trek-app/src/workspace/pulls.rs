//! The pull requests of the projects, for the devices that have their page open
//! (`remote::pull_requests` tells them): reading them from GitHub, and how often.
//!
//! GitHub is asked only while some device has the page open, by this computer alone, and every
//! device gets the one answer. A project is asked about only when devices are shown it at all
//! (`Workspace::workspace_projects`), and two projects of one repository are one question. Each is
//! read every minute while checks run there and every five otherwise ([`next_ms`]), less often when
//! GitHub's limit runs down. All of it counts with the cards' looks (`PrChecks::take_poll`), and
//! waits with them while offline or at the limit.

pub mod github;
pub mod stacks;

use super::Workspace;
use super::pr_checks::PrChecks;
use crate::pr_card::GhFailure;
use github::{Failed, Mergeable, Pull, Refused, Repo};
use gpui_kit::{AsyncApp, Context, Task, WeakEntity};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::time::Duration;
use trek_core::store::{Store, now_ms};

/// How often the open page is looked at: whether a project's time has come, and whether a thread
/// or a project changed what the rows say.
const TICK: Duration = Duration::from_secs(5);
const MINUTE_MS: i64 = 60_000;
/// The least time between two readings of a project, whoever asks (but [`AGAIN_MS`]).
pub const GAP_MS: i64 = 30_000;
/// The most repositories that are read.
const REPOS: usize = 40;
/// GitHub's own host. What holds everything up (no connection, its limit) is said of this one.
const GITHUB: &str = "github.com";
/// How long the thread of a pull request that's over is remembered: longer than it's listed.
const LINKS_MS: i64 = 30 * 24 * 60 * MINUTE_MS;
/// How many readings in a row come soon because GitHub hasn't worked out yet what can be merged:
/// it starts to when it's asked, and anew after each merge.
const UNKNOWN_TRIES: u32 = 3;
/// How long after the first of them the second comes: that's mostly enough for GitHub.
pub const AGAIN_MS: i64 = 10_000;

/// How long until a repository's next reading. `soon`: checks run there. `left`: how much of
/// GitHub's limit is, in percent.
pub fn next_ms(soon: bool, left: u64) -> i64 {
    slower(if soon { MINUTE_MS } else { 5 * MINUTE_MS }, left)
}

fn slower(ms: i64, left: u64) -> i64 {
    ms * match left {
        0..35 => 4,
        35..50 => 2,
        _ => 1,
    }
}

/// A pull request GitHub hadn't worked out yet: whether it can be merged.
#[derive(Debug, Clone)]
struct Unknown {
    oid: String,
    base: String,
    /// How many readings in a row, and when the first was.
    looks: u32,
    first: i64,
    /// What GitHub last said of the same commit and base, where that's enough to go by.
    was: Option<(Mergeable, bool)>,
}

/// What a repository's pull requests were when they were last read.
#[derive(Debug, Clone, Default)]
pub struct Reading {
    pub pulls: github::Pulls,
    /// When GitHub gave them. 0: never yet.
    pub at: i64,
    /// Why the last try gave nothing.
    pub refused: Option<Refused>,
    tried_at: i64,
    next_at: i64,
    /// By number.
    unknown: HashMap<u64, Unknown>,
    /// One of them was merged or closed while an answer was on its way, which may not know.
    moved: bool,
    /// The names of failed checks, by pull request: its commit and counts, and what was said.
    names: HashMap<u64, (String, github::Checks, Failed)>,
}

impl Reading {
    #[cfg(test)]
    fn with(pull: Pull, failed: Failed) -> Self {
        let of = (pull.oid.clone(), pull.checks.unwrap_or_default(), failed);
        let mut r = Self::default();
        r.names.insert(pull.number, of);
        r.pulls.open.push(pull);
        r
    }

    /// The names of `pull`'s failed checks, once they're read.
    pub fn failed(&self, pull: &Pull) -> Option<&Failed> {
        let checks = pull.checks?;
        let (oid, of, failed) = self.names.get(&pull.number)?;
        (*oid == pull.oid && *of == checks).then_some(failed)
    }

    /// The names of the failed checks of the pull request `number`, for its row.
    pub fn failing(&self, number: u64) -> &[String] {
        let pull = self.pulls.open.iter().find(|p| p.number == number);
        pull.and_then(|p| self.failed(p)).map_or(&[], |f| &f.names)
    }

    /// GitHub didn't know yet whether some can be merged, and hasn't been asked again.
    fn asks_again(&self) -> bool {
        self.unknown.values().any(|u| u.looks == 1)
    }

    /// `pull`, which GitHub hasn't worked out, was looked at.
    fn looked(&self, pull: &Pull, now: i64) -> Unknown {
        let same = |oid: &str, base: &str| (oid, base) == (pull.oid.as_str(), pull.base.as_str());
        let before = self.unknown.get(&pull.number);
        match before.filter(|u| same(&u.oid, &u.base)).cloned() {
            Some(u) if u.looks > 1 || now - u.first < MINUTE_MS => Unknown {
                looks: u.looks + 1,
                ..u
            },
            // Long ago: GitHub may have begun anew since.
            Some(u) => Unknown { first: now, ..u },
            None => {
                let mut was = self.pulls.open.iter();
                let was = was.find(|p| p.number == pull.number && same(&p.oid, &p.base));
                Unknown {
                    oid: pull.oid.clone(),
                    base: pull.base.clone(),
                    looks: 1,
                    first: now,
                    // (One that couldn't be merged for its checks may be by now.)
                    was: was
                        .filter(|p| p.clean || p.mergeable == Mergeable::Conflicts)
                        .map(|p| (p.mergeable, p.clean)),
                }
            }
        }
    }

    /// The pull request `number`, while GitHub works out whether it can be merged and is asked
    /// again in a moment. Not when it didn't know at a second look either, or none came.
    fn working_out(&self, number: u64, now: i64) -> Option<&Unknown> {
        let u = self.unknown.get(&number)?;
        (u.looks == 1 && now - u.first < MINUTE_MS && self.refused.is_none()).then_some(u)
    }

    pub fn works_out(&self, number: u64, now: i64) -> bool {
        self.working_out(number, now).is_some()
    }

    /// The pull requests with what the names told: a check that fails only because its run was
    /// cancelled isn't a failed one. After a merge GitHub works out anew whether the others can be
    /// merged: until the second look they stand as they were last known.
    pub fn told(&self, now: i64) -> github::Pulls {
        let mut pulls = self.pulls.clone();
        for p in &mut pulls.open {
            if let Some(was) = self.working_out(p.number, now).and_then(|u| u.was) {
                (p.mergeable, p.clean) = was;
            }
            if let Some(f) = self.failed(p).filter(|f| f.whole).cloned()
                && let Some(c) = p.checks.as_mut()
            {
                c.failed = f.names.len() as u32;
                c.cancelled = f.cancelled;
            }
        }
        pulls
    }
}

#[derive(Default)]
pub struct PullList {
    /// By project folder: the repository its origin is, as far as it was looked up.
    repos: HashMap<PathBuf, Option<Repo>>,
    /// The page was closed since: an origin may be another by now, and each is looked up again.
    look_up: bool,
    read: HashMap<Repo, Reading>,
    /// Repositories GitHub calls something else now than the origin does.
    renamed: HashMap<Repo, Repo>,
    /// Who `gh` is signed in as, by host.
    viewers: HashMap<String, String>,
    /// The thread of a pull request, by its address, kept once it's over.
    links: HashMap<String, String>,
    /// Why nothing at all could be asked, and until when.
    pub failure: Option<(GhFailure, Option<i64>)>,
    pub reading: bool,
    /// How much of its limit is left, in percent, by host.
    left: HashMap<String, u64>,
    ticker: Option<Task<()>>,
    /// The list as devices were last told it (`remote::pull_requests`).
    pub told: trek_remote::PullRequests,
    /// As if a device had the page open.
    #[cfg(any(test, feature = "test-support"))]
    pub open: bool,
}

/// A repository with the projects that are checkouts of it, the first listed first.
pub struct Listed {
    pub repo: Repo,
    pub projects: Vec<String>,
}

/// The repositories devices may be shown, and what's still to be found out about them.
#[derive(Default)]
pub struct Shown {
    pub repos: Vec<Listed>,
    /// Folders whose repository hasn't been looked up.
    unknown: Vec<PathBuf>,
    /// Projects past the most that are read.
    pub not_asked: Vec<String>,
}

impl Shown {
    /// Some project's repository isn't known yet.
    pub fn waits(&self) -> bool {
        !self.unknown.is_empty()
    }
}

/// How a reading goes on after a question that had no answer.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Next {
    Repos,
    /// Nothing more of this host's.
    Host,
    Nothing,
}

impl PullList {
    pub fn load(store: &Store) -> Self {
        let links = store.pr_links(now_ms() - LINKS_MS).unwrap_or_default();
        Self {
            links: links.into_iter().collect(),
            ..Default::default()
        }
    }

    pub fn reading_of(&self, repo: &Repo) -> Option<&Reading> {
        self.read.get(repo)
    }

    pub fn viewer(&self, repo: &Repo) -> Option<&str> {
        self.viewers.get(&repo.host).map(String::as_str)
    }

    /// As if `ms` had passed since every reading.
    #[cfg(any(test, feature = "test-support"))]
    pub fn readings_were(&mut self, ms: i64) {
        for r in self.read.values_mut() {
            r.tried_at -= ms;
            r.next_at -= ms;
            r.unknown.values_mut().for_each(|u| u.first -= ms);
        }
    }

    /// The pull request at `url` is from `thread` (`shots`' `pulls-demo`).
    #[cfg(feature = "shots")]
    pub fn link(&mut self, url: &str, thread: &str) {
        self.links.insert(url.to_lowercase(), thread.to_string());
    }

    /// Every repository's time has come (`shots`' `pulls-demo`).
    #[cfg(feature = "shots")]
    pub fn read_again(&mut self) {
        for r in self.read.values_mut() {
            (r.tried_at, r.next_at) = (0, 0);
        }
    }

    /// `link` (an address in lower case) by the name its repository has now, where it was renamed.
    fn link_now(&self, link: &str) -> Option<String> {
        self.renamed.iter().find_map(|(was, is)| {
            let number = link.strip_prefix(&was.pulls_url().to_lowercase())?;
            Some(format!("{}{number}", is.pulls_url().to_lowercase()))
        })
    }

    /// The one at `link` is over: its repository is due, also after an answer that's on its way.
    fn moved(&mut self, link: &str) {
        let now = self.link_now(link);
        let now = now.as_deref().unwrap_or(link);
        for (repo, r) in &mut self.read {
            let listed = |p: &Pull| repo.url(p.number).eq_ignore_ascii_case(now);
            if r.pulls.open.iter().any(listed) {
                r.next_at = 0;
                r.moved = self.reading;
            }
        }
    }

    /// What was said of `asked`, by the name GitHub has for it now, which is given back.
    fn keep(&mut self, asked: &Repo, answer: Result<github::Pulls, Refused>, now: i64) -> Repo {
        let named = answer.as_ref().ok().and_then(|p| p.named.clone());
        let repo = named.map_or(asked.clone(), |(owner, name)| Repo {
            host: asked.host.clone(),
            owner,
            name,
        });
        if repo != *asked {
            for r in self.repos.values_mut().flatten().filter(|r| **r == *asked) {
                *r = repo.clone();
            }
            if let Some(r) = self.read.remove(asked) {
                self.read.entry(repo.clone()).or_insert(r);
            }
            self.renamed.insert(asked.clone(), repo.clone());
        } else if answer == Err(Refused::NoAccess) {
            // Its old name may be another's by now.
            self.renamed.retain(|_, to| to != asked);
        }
        let left = self.left.get(&repo.host).copied().unwrap_or(100);
        let r = self.read.entry(repo.clone()).or_default();
        r.tried_at = now;
        match answer {
            Ok(mut pulls) => {
                // One that GitHub gave as nothing stays as it was last read, and the list is as
                // old as that.
                let mut at = now;
                if pulls.lost {
                    let given = |p: &Pull| {
                        let mut all = pulls.open.iter().chain(&pulls.closed);
                        all.any(|g| g.number == p.number)
                    };
                    let kept = r.pulls.open.iter().filter(|p| !given(p));
                    let kept: Vec<Pull> = kept.cloned().collect();
                    if !kept.is_empty() {
                        at = r.at;
                        pulls.open.extend(kept);
                    }
                }
                let unknown = pulls.open.iter();
                let unknown = unknown.filter(|p| p.mergeable == Mergeable::Unknown);
                let looks = |p: &Pull| (p.number, r.looked(p, now));
                r.unknown = unknown.map(looks).collect();
                let soon = stacks::running(&pulls)
                    || (r.unknown.values()).any(|u| (1..=UNKNOWN_TRIES).contains(&u.looks));
                let next = match r.asks_again() {
                    true => slower(AGAIN_MS, left),
                    false => next_ms(soon, left),
                };
                r.names
                    .retain(|n, _| pulls.open.iter().any(|p| p.number == *n));
                (r.pulls, r.at, r.refused) = (pulls, at, None);
                r.next_at = match std::mem::take(&mut r.moved) {
                    true => 0,
                    false => now + next,
                };
            }
            // What was there isn't to be shown to someone who has no access to it (any more).
            Err(why) => {
                if why == Refused::NoAccess {
                    (r.pulls, r.at) = (Default::default(), 0);
                }
                r.refused = Some(why);
                r.next_at = now + next_ms(false, left);
            }
        }
        repo
    }
}

impl Workspace {
    /// As if Trek had been started again, with the page open.
    #[cfg(any(test, feature = "test-support"))]
    pub fn pulls_restarted(&mut self) {
        self.pulls = PullList::load(&self.store);
        self.pulls.open = true;
    }

    /// Whether any device has the page open.
    fn pulls_open(&self) -> bool {
        #[cfg(any(test, feature = "test-support"))]
        if self.pulls.open {
            return true;
        }
        (self.remote.as_ref()).is_some_and(|r| r.handle.pull_requests_open())
    }

    /// The repositories of the projects devices are shown.
    pub fn pulls_shown(&self) -> Shown {
        let mut shown = Shown::default();
        // A folder whose files are in the cloud waits to be read, and isn't.
        let projects = self.workspace_projects();
        for p in projects
            .into_iter()
            .filter(|p| p.is_repo && !p.in_the_cloud)
        {
            let repo = match self.pulls.repos.get(&p.path) {
                Some(Some(repo)) => repo,
                Some(None) => continue,
                None => {
                    shown.unknown.push(p.path.clone());
                    continue;
                }
            };
            match shown.repos.iter().position(|l| l.repo == *repo) {
                Some(ix) => shown.repos[ix].projects.push(p.id.clone()),
                None if shown.repos.len() < REPOS => shown.repos.push(Listed {
                    repo: repo.clone(),
                    projects: vec![p.id.clone()],
                }),
                None => shown.not_asked.push(p.id.clone()),
            }
        }
        shown
    }

    /// A device opened the page, or asks for another look (`again`): what hasn't been read for
    /// [`GAP_MS`] is, and the page is followed from now on.
    pub fn pulls_opened(&mut self, again: bool, cx: &mut Context<Self>) {
        if again {
            self.pr_checks.try_again();
        }
        // (Also while the last page's reading goes on: that one looked before.)
        if self.pulls.ticker.is_none() {
            self.pulls.look_up = true;
        }
        self.pulls_read(true, cx);
        if self.pulls.ticker.is_none() {
            self.pulls.ticker = Some(cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(TICK).await;
                    let open = this.update(cx, |this, cx| this.pulls_tick(cx));
                    if !open.unwrap_or(false) {
                        break;
                    }
                }
            }));
        }
    }

    /// The open page's beat. False once no device has it open: nothing is read from then on.
    pub fn pulls_tick(&mut self, cx: &mut Context<Self>) -> bool {
        if !self.pulls_open() {
            self.pulls.ticker = None;
            return false;
        }
        self.pulls_read(false, cx);
        self.push_pull_requests();
        true
    }

    /// The pull request at `url` was merged or closed, as its card in `thread` saw: its
    /// repository is read again at the next beat, and its row still opens the thread.
    pub(super) fn pulls_moved(&mut self, thread: &str, url: &str) {
        let link = url.to_lowercase();
        self.pulls.moved(&link);
        if self.pulls.links.get(&link).is_none_or(|id| id != thread) {
            let _ = self.store.add_pr_link(&link, thread, now_ms());
            self.pulls.links.insert(link, thread.to_string());
        }
    }

    /// The repositories whose time has come, those read longest ago first. `first`: someone asks.
    fn pulls_due(&self, first: bool, now: i64) -> Vec<Repo> {
        let at = |repo: &Repo| match self.pulls.read.get(repo) {
            None => 0,
            Some(r) if first => (r.tried_at + GAP_MS).min(r.next_at),
            Some(r) if r.asks_again() => r.next_at.max(r.tried_at + AGAIN_MS),
            Some(r) => r.next_at.max(r.tried_at + GAP_MS),
        };
        let mut due: Vec<Repo> = (self.pulls_shown().repos.into_iter())
            .map(|l| l.repo)
            .filter(|repo| at(repo) <= now)
            .collect();
        // Those at one host together: a question goes to one.
        due.sort_by(|a, b| (&a.host, at(a), a).cmp(&(&b.host, at(b), b)));
        due
    }

    fn pulls_read(&mut self, first: bool, cx: &mut Context<Self>) {
        let now = now_ms();
        if self.pulls.reading {
            return;
        }
        // A wait that's over isn't said any more, though nothing may be due yet.
        if let Some((GhFailure::RateLimited, Some(until))) = self.pulls.failure
            && until <= now
        {
            self.pulls.failure = None;
        }
        let unknown = match self.pulls.look_up {
            true => (self.workspace_projects().into_iter())
                .filter(|p| p.is_repo && !p.in_the_cloud)
                .map(|p| p.path.clone())
                .collect(),
            false => self.pulls_shown().unknown,
        };
        if unknown.is_empty() && self.pulls_due(first, now).is_empty() {
            return;
        }
        if let Some(why) = self.pr_checks.refuses(now) {
            self.pulls.failure = Some(why);
            if unknown.is_empty() {
                return;
            }
        }
        // The routine looks' share of the hour is used up: what there is stays as it is.
        if !first && unknown.is_empty() && !self.pr_checks.routine_left(now) {
            return;
        }
        (self.pulls.reading, self.pulls.look_up) = (true, false);
        let task = cx.spawn(async move |this, cx| {
            pulls_reading(&this, unknown, first, cx).await;
            let _ = this.update(cx, |this, _| {
                this.pulls.reading = false;
                this.push_pull_requests();
            });
        });
        self.keep(task);
    }

    /// Those of `repos` to ask about now, counting the question. None: nothing may be asked any
    /// more, as the page is closed or a limit is reached. A reading takes a while, and a project
    /// may have been hidden since it began.
    fn pulls_to_ask(&mut self, repos: &[Repo], first: bool) -> Option<Vec<Repo>> {
        if !self.pulls_open() {
            return None;
        }
        let shown: HashSet<Repo> = self
            .pulls_shown()
            .repos
            .into_iter()
            .map(|l| l.repo)
            .collect();
        let asked: Vec<Repo> = repos
            .iter()
            .filter(|r| shown.contains(r))
            .cloned()
            .collect();
        (asked.is_empty() || self.pulls_may_ask(first)).then_some(asked)
    }

    /// Whether a question may go out now, counting it. Not: why, for the page to say.
    fn pulls_may_ask(&mut self, first: bool) -> bool {
        let now = now_ms();
        let take = match first {
            true => PrChecks::take_first,
            false => PrChecks::take_poll,
        };
        if take(&mut self.pr_checks, now) {
            return true;
        }
        self.pulls.failure = self.pr_checks.refuses(now);
        false
    }

    /// A question about `repos`, which are at one host, had no answer.
    fn pulls_failed(&mut self, why: GhFailure, repos: &[Repo], cx: &mut Context<Self>) -> Next {
        let now = now_ms();
        let host = repos.first().map_or(GITHUB, |r| &r.host).to_string();
        let held = matches!(why, GhFailure::Offline | GhFailure::RateLimited);
        let next = match why {
            GhFailure::NoGh => Next::Nothing,
            _ if held && host == GITHUB => Next::Nothing,
            // A company's own server that isn't reached holds up nothing but itself.
            GhFailure::SignedOut => Next::Host,
            _ if held => Next::Host,
            _ => Next::Repos,
        };
        if next == Next::Nothing {
            let url = format!("https://{host}/");
            self.pr_checks_gh_failed(why, Some(&url), cx);
            let until = self.pr_checks.refuses(now).and_then(|(_, until)| until);
            self.pulls.failure = Some((why, until));
        }
        let of: Vec<Repo> = match next {
            Next::Host => (self.pulls_shown().repos.into_iter())
                .map(|l| l.repo)
                .filter(|r| r.host == host)
                .collect(),
            _ => repos.to_vec(),
        };
        for repo in of {
            let r = self.pulls.read.entry(repo).or_default();
            r.tried_at = now;
            // As soon as `PrChecks` lets anything go out again, where that's what it waits for.
            r.next_at = match next == Next::Nothing && held {
                true => now,
                false => now + next_ms(false, 100),
            };
            r.refused = match why {
                GhFailure::SignedOut => Some(Refused::SignedOut),
                _ if next == Next::Nothing => r.refused,
                _ => Some(Refused::Other),
            };
        }
        next
    }

    /// How much is left of the limit at `host`. Near GitHub's own, nothing more goes out at all.
    fn pulls_rate(&mut self, host: &str, rate: Option<github::Rate>) {
        if let Some(r) = rate {
            let left = r.left.saturating_mul(100) / r.limit;
            self.pulls.left.insert(host.to_string(), left);
            if host == GITHUB {
                self.pr_checks.rate_left(r.limit, r.left, r.reset_at);
            }
        }
    }

    /// The pull requests among `repos` whose failed checks have no names yet. None of a project
    /// that was hidden since `repos` were asked about.
    fn pulls_nameless(&self, repos: &[Repo]) -> Vec<(Repo, u64)> {
        let shown = self.pulls_shown().repos;
        let of = |repo: &Repo| {
            let r = self.pulls.read.get(repo)?;
            let nameless = |p: &&Pull| {
                p.checks.is_some_and(|c| c.failed > 0) && !p.draft && r.failed(p).is_none()
            };
            let numbers = r.pulls.open.iter().filter(nameless).map(|p| p.number);
            Some(numbers.map(|n| (repo.clone(), n)).collect::<Vec<_>>())
        };
        let repos = repos.iter().filter(|r| shown.iter().any(|l| l.repo == **r));
        let mut out: Vec<_> = repos.filter_map(of).flatten().collect();
        out.truncate(github::NAMES_AT_ONCE);
        out
    }
}

/// Read what's due, a question at a time: what each tells is pushed as it comes.
async fn pulls_reading(
    this: &WeakEntity<Workspace>,
    unknown: Vec<PathBuf>,
    first: bool,
    cx: &mut AsyncApp,
) {
    let found = cx
        .background_executor()
        .spawn(async move {
            let repo = |p: PathBuf| {
                let url = crate::machines::clone::origin_url(&p);
                (p, url.as_deref().and_then(Repo::of_url))
            };
            unknown.into_iter().map(repo).collect::<Vec<_>>()
        })
        .await;
    let Ok((due, gh)) = this.update(cx, |this, _| {
        for (path, repo) in found {
            let now = repo.map(|r| this.pulls.renamed.get(&r).cloned().unwrap_or(r));
            this.pulls.repos.insert(path, now);
        }
        (this.pulls_due(first, now_ms()), this.pr_checks.gh_path())
    }) else {
        return;
    };
    let mut passed_over: Option<&str> = None;
    for repos in due
        .chunk_by(|a, b| a.host == b.host)
        .flat_map(|at| at.chunks(github::AT_ONCE))
    {
        let host = repos[0].host.as_str();
        if passed_over == Some(host) {
            continue;
        }
        let asked = this.update(cx, |this, _| this.pulls_to_ask(repos, first));
        let Ok(Some(asked)) = asked else {
            return;
        };
        if asked.is_empty() {
            continue;
        }
        let (repos, path) = (asked.clone(), gh.clone());
        let answer = cx
            .background_executor()
            .spawn(async move { github::fetch(path.as_deref(), &repos) })
            .await;
        let nameless = this.update(cx, |this, cx| {
            let answer = match answer {
                Ok(answer) => answer,
                Err(why) => {
                    let next = this.pulls_failed(why, &asked, cx);
                    this.push_pull_requests();
                    return Err(next);
                }
            };
            this.pr_checks.gh_fine();
            this.pulls.failure = None;
            this.pulls_rate(host, answer.rate);
            if let Some(viewer) = answer.viewer {
                this.pulls.viewers.insert(host.to_string(), viewer);
            }
            let mut read: Vec<Repo> = (asked.iter().zip(answer.repos))
                .map(|(repo, answer)| this.pulls.keep(repo, answer, now_ms()))
                .collect();
            // (Two names may have been one repository's.)
            read.sort();
            read.dedup();
            let nameless = this.pulls_nameless(&read);
            this.push_pull_requests();
            match nameless.is_empty() || (this.pulls_open() && this.pulls_may_ask(first)) {
                true => Ok(nameless),
                false => Err(Next::Nothing),
            }
        });
        let nameless = match nameless {
            Ok(Ok(nameless)) if nameless.is_empty() => continue,
            Ok(Ok(nameless)) => nameless,
            Ok(Err(Next::Repos)) => continue,
            Ok(Err(Next::Host)) => {
                passed_over = Some(host);
                continue;
            }
            Ok(Err(Next::Nothing)) | Err(_) => return,
        };
        let (asked, path) = (nameless.clone(), gh.clone());
        let names = cx
            .background_executor()
            .spawn(async move { github::fetch_names(path.as_deref(), &asked) })
            .await;
        let _ = this.update(cx, |this, _| {
            // The list is there without them: they're asked for again with the next reading.
            let Ok((names, rate)) = names else {
                return;
            };
            this.pulls_rate(host, rate);
            for ((repo, number), failed) in nameless.into_iter().zip(names) {
                let Some(r) = this.pulls.read.get_mut(&repo) else {
                    continue;
                };
                let pull = r.pulls.open.iter().find(|p| p.number == number);
                // (Of a commit pushed since, they'd be another's.)
                if let (Some(p), Some(failed)) = (pull, failed)
                    && let Some(checks) = p.checks
                    && failed.oid == p.oid
                {
                    r.names.insert(number, (p.oid.clone(), checks, failed));
                }
            }
            this.push_pull_requests();
        });
    }
}

impl Workspace {
    /// The thread each pull request is from, among `listed`: the one that opened it, or the newest
    /// that works in a worktree on its branch.
    pub(crate) fn pulls_threads(&mut self, listed: &HashSet<String>) -> PullThreads {
        let mut links = std::mem::take(&mut self.pulls.links);
        let mut branches = HashMap::new();
        for t in self.threads.iter().filter(|t| listed.contains(&t.id)) {
            for w in self.pr_checks.watching(&t.id) {
                links.insert(w.url().to_lowercase(), t.id.clone());
            }
            if let (Some(wt), Some(project)) = (&t.worktree, &t.project_id) {
                let at = branches.entry((project.clone(), wt.branch.clone()));
                at.and_modify(|(id, newest): &mut (String, i64)| {
                    if t.updated_at > *newest {
                        (*id, *newest) = (t.id.clone(), t.updated_at);
                    }
                })
                .or_insert((t.id.clone(), t.updated_at));
            }
        }
        let renamed: Vec<(String, String)> = (links.iter())
            .filter_map(|(link, id)| Some((self.pulls.link_now(link)?, id.clone())))
            .collect();
        for (link, id) in renamed {
            links.entry(link).or_insert(id);
        }
        self.pulls.links = links.clone();
        links.retain(|_, id| listed.contains(id));
        PullThreads { links, branches }
    }
}

/// See [`Workspace::pulls_threads`].
pub(crate) struct PullThreads {
    links: HashMap<String, String>,
    branches: HashMap<(String, String), (String, i64)>,
}

impl PullThreads {
    pub fn of(&self, listed: &Listed, pull: &Pull) -> Option<&str> {
        let url = listed.repo.url(pull.number).to_lowercase();
        if let Some(id) = self.links.get(&url) {
            return Some(id);
        }
        // A fork's branch may have any name.
        let projects = listed.projects.iter().filter(|_| !pull.fork);
        projects
            .filter_map(|p| self.branches.get(&(p.clone(), pull.head.clone())))
            .max_by_key(|(_, at)| *at)
            .map(|(id, _)| id.as_str())
    }
}
