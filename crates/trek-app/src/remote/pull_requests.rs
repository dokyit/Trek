//! The list of pull requests as devices get it (feature `pull_requests`,
//! `trek_remote::protocol::pull_requests`): whole when one opens the page, and from then on what
//! changed. What GitHub says, and when it's asked, is `workspace::pulls`.
//!
//! Titles, branches and names are other people's words: they go as plain text of a certain length.
//! Addresses are made here, from the repository's name and a number.

use super::designs::plain;
use crate::pr_card::GhFailure;
use crate::workspace::Workspace;
use crate::workspace::pulls::github::{Pull, Refused, Review};
use crate::workspace::pulls::stacks::{self, Placed};
use crate::workspace::pulls::{Listed, PullThreads, Reading};
use gpui_kit::Context;
use std::collections::{HashMap, HashSet};
use trek_core::store::now_ms;
use trek_remote as tr;
use trek_remote::{PullProblem, PullRow, PullState, PullStatus};

/// The most of a title, a branch, a check's name and a person's that's sent, in characters.
const TITLE: usize = 200;
const BRANCH: usize = 80;
const NAME: usize = 60;
/// How many failed checks are named.
const NAMED: usize = 3;
/// How long closed ones are listed.
const CLOSED_FOR_MS: i64 = 14 * 24 * 3_600_000;

fn row(
    listed: &Listed,
    reading: &Reading,
    pull: &Pull,
    placed: &Placed,
    threads: &PullThreads,
    project_of: &HashMap<&str, &str>,
) -> PullRow {
    let checks = pull.checks.unwrap_or_default();
    let thread = threads.of(listed, pull);
    // Of two checkouts of one repository, the one the thread works in.
    let project = thread
        .and_then(|t| project_of.get(t))
        .filter(|p| listed.projects.iter().any(|l| l == *p))
        .map(|p| p.to_string());
    PullRow {
        key: listed.repo.key(pull.number),
        number: pull.number,
        title: plain(&pull.title, TITLE),
        url: listed.repo.url(pull.number),
        project_id: project
            .or_else(|| listed.projects.first().cloned())
            .unwrap_or_default(),
        section: "open".into(),
        needs_you: placed.needs_you,
        state: placed.state,
        stack: None,
        after: placed.after,
        base: plain(&pull.base, BRANCH),
        passed: checks.passed,
        left: checks.left,
        failed: checks.failed,
        failing: (reading.failing(pull.number).iter())
            .filter(|_| checks.failed > 0)
            .take(NAMED)
            .map(|n| plain(n, NAME))
            .collect(),
        approved: pull.review == Review::Approved,
        author: pull.author.as_deref().map(|a| plain(a, NAME)),
        at: pull.at,
        thread_id: thread.map(str::to_string),
    }
}

/// What changed from `old` to `new`, whose `rev` is the next. None: nothing.
fn change(old: &tr::PullRequests, new: &tr::PullRequests) -> Option<tr::PullRequestsChanged> {
    let was: HashMap<&str, &PullRow> = old.pulls.iter().map(|r| (r.key.as_str(), r)).collect();
    let is: HashSet<&str> = new.pulls.iter().map(|r| r.key.as_str()).collect();
    let keys =
        |l: &tr::PullRequests| -> Vec<String> { l.pulls.iter().map(|r| r.key.clone()).collect() };
    let order = keys(new);
    let change = tr::PullRequestsChanged {
        from: old.rev,
        rev: old.rev + 1,
        pulls: (new.pulls.iter())
            .filter(|r| was.get(r.key.as_str()) != Some(r))
            .cloned()
            .collect(),
        gone: (old.pulls.iter())
            .filter(|r| !is.contains(r.key.as_str()))
            .map(|r| r.key.clone())
            .collect(),
        order: (keys(old) != order).then_some(order),
        status: (old.status != new.status).then(|| new.status.clone()),
    };
    let none = change.pulls.is_empty()
        && change.gone.is_empty()
        && change.order.is_none()
        && change.status.is_none();
    (!none).then_some(change)
}

fn why(failure: GhFailure) -> &'static str {
    match failure {
        GhFailure::Offline => "offline",
        GhFailure::RateLimited => "limited",
        GhFailure::SignedOut => "signed_out",
        GhFailure::NoGh => "no_gh",
        GhFailure::Gone | GhFailure::Other => "failed",
    }
}

impl Workspace {
    /// A device opens the page or asks for another look: the list as it is, at once.
    pub(super) fn remote_pull_requests(
        &mut self,
        req: tr::PullRequestsRequest,
        reply: tr::Reply<tr::PullRequests>,
        cx: &mut Context<Self>,
    ) {
        self.pulls_opened(req.again, cx);
        self.push_pull_requests();
        let _ = reply.send(Ok(self.pulls.told.clone()));
    }

    /// Tell the devices that have the page open what changed in the list since they were last told.
    pub(crate) fn push_pull_requests(&mut self) {
        let (pulls, status) = self.pull_rows();
        let old = &self.pulls.told;
        let mut new = tr::PullRequests {
            rev: old.rev,
            pulls,
            status,
        };
        let Some(change) = change(old, &new) else {
            return;
        };
        new.rev = change.rev;
        self.pulls.told = new;
        if let Some(remote) = self.remote.as_ref() {
            remote.handle.push(tr::HostEvent::PullRequests(change));
        }
    }

    /// Every row in order, and how the reading goes.
    fn pull_rows(&mut self) -> (Vec<PullRow>, PullStatus) {
        let now = now_ms();
        let listed: HashSet<String> = self.remote_threads().iter().map(|t| t.id.clone()).collect();
        let threads = self.pulls_threads(&listed);
        let project_of: HashMap<&str, &str> = (self.threads.iter())
            .filter_map(|t| Some((t.id.as_str(), t.project_id.as_deref()?)))
            .collect();
        let shown = self.pulls_shown();
        let mut open: Vec<(bool, i64, Vec<PullRow>)> = vec![];
        let mut closed: Vec<PullRow> = vec![];
        let mut status = PullStatus {
            reading: self.pulls.reading,
            no_projects: shown.repos.is_empty() && !shown.waits(),
            ..Default::default()
        };
        let mut problem = |why: &str, project_ids: Vec<String>, until: Option<i64>| {
            let there = (status.problems.iter_mut())
                .find(|p: &&mut PullProblem| p.why == why && !p.project_ids.is_empty());
            match there {
                Some(p) => p.project_ids.extend(project_ids),
                None => status.problems.push(PullProblem {
                    why: why.into(),
                    project_ids,
                    until,
                }),
            }
        };
        if let Some((failure, until)) = self.pulls.failure {
            problem(why(failure), vec![], until);
        }
        if !shown.not_asked.is_empty() {
            problem("not_asked", shown.not_asked.clone(), None);
        }
        let (mut read_at, mut left_out) = (None::<i64>, 0u32);
        // Some repository was neither read nor refused yet.
        let mut unread = shown.waits();
        let signed_out = |l: &&Listed| {
            let of = self.pulls.reading_of(&l.repo);
            of.is_some_and(|r| r.refused == Some(Refused::SignedOut))
        };
        let without: Vec<&Listed> = shown.repos.iter().filter(signed_out).collect();
        if !without.is_empty() {
            // No login for anything there is, or for these.
            let all = without.len() == shown.repos.len();
            let of = without.iter().filter(|_| !all);
            let projects = of.flat_map(|l| l.projects.clone()).collect();
            problem("signed_out", projects, None);
        }
        for l in &shown.repos {
            let Some(reading) = self.pulls.reading_of(&l.repo) else {
                unread = true;
                continue;
            };
            let mut gaps = reading.pulls.gaps;
            match reading.refused {
                Some(Refused::NoAccess) => problem("no_access", l.projects.clone(), None),
                Some(Refused::Other) => problem("failed", l.projects.clone(), None),
                Some(Refused::SignedOut) => {}
                None => unread |= reading.at == 0,
            }
            if reading.at == 0 {
                continue;
            }
            read_at = Some(read_at.map_or(reading.at, |at| at.min(reading.at)));
            let pulls = reading.told(now);
            left_out =
                left_out.saturating_add(
                    (pulls.open_count as usize).saturating_sub(pulls.open.len()) as u32,
                );
            let by_number: HashMap<u64, &Pull> = pulls.open.iter().map(|p| (p.number, p)).collect();
            let theirs = |p: &Pull| threads.of(l, p).is_some();
            for group in stacks::groups(&pulls, self.pulls.viewer(&l.repo), &theirs) {
                let (needs, at) = (group.needs_you(), group.at);
                // One GitHub is working out isn't read yet; one it can't tell of is a gap.
                for r in group.rows.iter().filter(|r| r.may_be_ready) {
                    match reading.works_out(r.number, now) {
                        true => unread = true,
                        false => gaps = true,
                    }
                }
                let mut rows: Vec<PullRow> = (group.rows.iter())
                    .filter_map(|placed| {
                        let pull = by_number.get(&placed.number)?;
                        Some(row(l, reading, pull, placed, &threads, &project_of))
                    })
                    .collect();
                let stack = rows
                    .first()
                    .filter(|_| rows.len() > 1)
                    .map(|r| r.key.clone());
                for r in &mut rows {
                    r.stack = stack.clone();
                    if needs {
                        r.section = "needs_you".into();
                    }
                }
                open.push((needs, at, rows));
            }
            // The rows say what was read. One that waits for the user may not be marked.
            if gaps && reading.refused.is_none() {
                problem("failed", l.projects.clone(), None);
            }
            for p in pulls.closed.iter().filter(|p| now - p.at < CLOSED_FOR_MS) {
                let placed = Placed {
                    number: p.number,
                    state: match p.merged {
                        true => PullState::Merged,
                        false => PullState::Closed,
                    },
                    needs_you: false,
                    may_be_ready: false,
                    after: None,
                };
                closed.push(PullRow {
                    section: "closed".into(),
                    ..row(l, reading, p, &placed, &threads, &project_of)
                });
            }
        }
        open.sort_by(|a, b| {
            let first = |g: &(bool, i64, Vec<PullRow>)| (!g.0, -g.1);
            let key = |g: &(bool, i64, Vec<PullRow>)| g.2.first().map(|r| r.key.clone());
            first(a).cmp(&first(b)).then_with(|| key(a).cmp(&key(b)))
        });
        closed.sort_by(|a, b| b.at.cmp(&a.at).then_with(|| a.key.cmp(&b.key)));
        closed.truncate(tr::MAX_CLOSED_PULLS);
        let mut rows: Vec<PullRow> = vec![];
        for (_, _, group) in open {
            // A stack is listed whole or not at all.
            match rows.len() + group.len() <= tr::MAX_OPEN_PULLS {
                true => rows.extend(group),
                false => left_out = left_out.saturating_add(group.len() as u32),
            }
        }
        rows.extend(closed);
        // Until every one was looked at, it isn't read: "none open" would be a guess.
        status.read_at = read_at.filter(|_| !unread || self.pulls.failure.is_some());
        status.left_out = left_out;
        (rows, status)
    }
}

#[cfg(test)]
#[path = "pull_requests_tests.rs"]
mod tests;
