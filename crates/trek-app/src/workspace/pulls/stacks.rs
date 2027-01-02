//! Where each of a repository's pull requests stands, which stand on one another, and which wait
//! for the user. All from what GitHub said, and never more than it said: one it's unsure of is
//! open, not ready.

use super::github::{Checks, Mergeable, Pull, Pulls, Review};
use std::collections::{HashMap, HashSet};
use trek_remote::PullState;

/// Pull requests to show together: one alone, or a stack with the first to merge at the top.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    pub rows: Vec<Placed>,
    /// When anything in it changed last.
    pub at: i64,
}

impl Group {
    pub fn needs_you(&self) -> bool {
        self.rows.iter().any(|r| r.needs_you)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Placed {
    pub number: u64,
    pub state: PullState,
    pub needs_you: bool,
    /// It's the user's own, and ready or not: GitHub didn't say enough to tell.
    pub may_be_ready: bool,
    /// The one it stands on, open or merged.
    pub after: Option<u64>,
}

/// Branches many pull requests go into and that stay. One of them on its way into another (a
/// release) is no reason for those that go into it to wait.
fn stays(branch: &str, default: &str) -> bool {
    const NAMES: &[&str] = &[
        "main",
        "master",
        "trunk",
        "develop",
        "development",
        "dev",
        "next",
        "staging",
        "stable",
        "production",
        "release",
    ];
    branch == default
        || NAMES.contains(&branch)
        || branch.starts_with("release/")
        || branch.starts_with("releases/")
}

/// By number, the number of the one each stands on, and those that go round in a circle.
fn parents(pulls: &Pulls) -> (HashMap<u64, u64>, HashSet<u64>) {
    let default = pulls.default_branch.as_str();
    // Only the repository's own branches: a fork's may have any name, this one's among them. What
    // goes into one may come from a fork.
    let own = pulls.open.iter().filter(|p| !p.fork);
    let mut from: HashMap<&str, &Pull> = HashMap::new();
    for p in own.filter(|p| !p.head.is_empty() && !stays(&p.head, default)) {
        // Two from one branch: the one on its way into the main branch, then the older.
        let first = |p: &Pull| (p.base != default, p.number);
        from.entry(&p.head)
            .and_modify(|there| {
                if first(p) < first(there) {
                    *there = p;
                }
            })
            .or_insert(p);
    }
    let mut on: HashMap<u64, u64> = (pulls.open.iter())
        .filter_map(|p| {
            let base = from.get(p.base.as_str())?;
            (base.number != p.number).then_some((p.number, base.number))
        })
        .collect();
    let mut circle = HashSet::new();
    for start in on.keys() {
        let (mut at, mut seen) = (*start, HashSet::new());
        while let Some(next) = on.get(&at) {
            if next == start {
                circle.insert(*start);
                break;
            }
            if !seen.insert(*next) {
                break;
            }
            at = *next;
        }
    }
    on.retain(|n, _| !circle.contains(n));
    (on, circle)
}

/// What's known of a pull request beside itself.
#[derive(Default)]
struct Beside {
    on: Option<u64>,
    /// It goes into the branch of this one, which is merged.
    on_merged: Option<u64>,
    /// What it stands on can't be told.
    unsure: bool,
}

fn state(p: &Pull, viewer: Option<&str>, beside: &Beside) -> PullState {
    let asked = viewer.is_some_and(|v| {
        p.author.as_deref() != Some(v) && p.asked.iter().any(|a| a.eq_ignore_ascii_case(v))
    });
    let checks = p.checks.unwrap_or_default();
    if p.draft {
        PullState::Draft
    } else if asked {
        PullState::NeedsReview
    } else if p.mergeable == Mergeable::Conflicts {
        PullState::Conflicts
    } else if checks.failed > 0 || p.fails {
        PullState::Failing
    } else if p.review == Review::ChangesRequested {
        PullState::ChangesRequested
    } else if checks.left > 0 {
        PullState::Running
    } else if beside.on.is_some() {
        PullState::After
    } else if beside.on_merged.is_some() {
        PullState::BaseMerged
    } else if p.review == Review::Required || (p.asks && p.review != Review::Approved) {
        PullState::Waiting
    } else if p.mergeable == Mergeable::Yes && p.clean && p.checks.is_some() && !beside.unsure {
        PullState::Ready
    } else if checks.cancelled > 0 {
        PullState::Cancelled
    } else if p.review == Review::Approved {
        PullState::Approved
    } else {
        PullState::Open
    }
}

/// The open ones in groups. `viewer`: who `gh` is signed in as. `theirs`: the user's own by other
/// signs (a thread here is on it); one is theirs too when they opened it.
pub fn groups(pulls: &Pulls, viewer: Option<&str>, theirs: &dyn Fn(&Pull) -> bool) -> Vec<Group> {
    let default = pulls.default_branch.as_str();
    let (on, circle) = parents(pulls);
    let merged: HashMap<&str, u64> = pulls
        .closed
        .iter()
        .filter(|p| p.merged && !p.fork && !stays(&p.head, default))
        .map(|p| (p.head.as_str(), p.number))
        .collect();
    let placed: HashMap<u64, (Placed, i64)> = pulls
        .open
        .iter()
        .map(|p| {
            let on = on.get(&p.number).copied();
            let on_merged = merged
                .get(p.base.as_str())
                .copied()
                .filter(|_| on.is_none());
            // Another's branch: whose, and whether that one is merged, may be with those that
            // weren't given.
            let unknown = on.is_none() && on_merged.is_none() && !stays(&p.base, default);
            let beside = Beside {
                on,
                on_merged,
                unsure: circle.contains(&p.number)
                    || p.base.is_empty()
                    || (unknown && !(pulls.whole() && pulls.closed_whole)),
            };
            let state = state(p, viewer, &beside);
            let own = viewer.is_some() && p.author.as_deref() == viewer || theirs(p);
            let needs_you = match state {
                PullState::NeedsReview => true,
                PullState::Ready | PullState::Failing | PullState::ChangesRequested => own,
                _ => false,
            };
            // Ready but for what GitHub didn't say: whether it merges, or what it stands on.
            let may_be_ready =
                own && matches!(
                    state,
                    PullState::Open | PullState::Approved | PullState::Cancelled
                ) && match p.mergeable {
                    Mergeable::Unknown => true,
                    Mergeable::Yes => p.clean && beside.unsure,
                    Mergeable::Conflicts => false,
                };
            let after = match state {
                PullState::BaseMerged => beside.on_merged,
                _ => on,
            };
            let placed = Placed {
                number: p.number,
                state,
                needs_you,
                may_be_ready,
                after,
            };
            (p.number, (placed, p.at))
        })
        .collect();
    let mut above: HashMap<u64, Vec<u64>> = HashMap::new();
    for (n, base) in &on {
        above.entry(*base).or_default().push(*n);
    }
    above.values_mut().for_each(|v| v.sort_unstable());
    let mut out: Vec<Group> = vec![];
    for p in pulls.open.iter().filter(|p| !on.contains_key(&p.number)) {
        let (mut rows, mut at, mut next) = (vec![], 0, vec![p.number]);
        while let Some(n) = next.pop() {
            if let Some((row, changed)) = placed.get(&n) {
                rows.push(row.clone());
                at = at.max(*changed);
            }
            next.extend(above.get(&n).into_iter().flatten().rev());
        }
        out.push(Group { rows, at });
    }
    out
}

/// Whether the repository is worth another look soon: a check is under way.
pub fn running(pulls: &Pulls) -> bool {
    let left = |c: Checks| c.left > 0;
    pulls.open.iter().any(|p| p.checks.is_some_and(left))
}

#[cfg(test)]
#[path = "stacks_tests.rs"]
mod tests;
