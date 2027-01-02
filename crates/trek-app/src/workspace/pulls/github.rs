//! What GitHub is asked about the projects' pull requests, and what its answer says. Nothing here
//! knows of projects, threads or phones, or runs anything but `gh`.
//!
//! One question is for up to [`AT_ONCE`] repositories: for each its open pull requests and those
//! closed last. Checks come as counts; the names of those that fail are a second question, for the
//! pull requests that have some. Whatever a part of the answer leaves out stays unknown here
//! ([`Mergeable::Unknown`], [`Pull::checks`]), as no answer isn't a good one.

use crate::pr_card::{self, CheckJson, CheckState, GhFailure};
use serde_json::Value;
use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::Path;

/// How many repositories one question is for.
pub const AT_ONCE: usize = 4;
/// How many open pull requests of a repository are asked for, the last changed first.
pub const OPEN: usize = 50;
/// And how many closed ones.
const CLOSED: usize = 20;
/// How many pull requests the names of failed checks are asked for at a time.
pub const NAMES_AT_ONCE: usize = 10;
/// And how many checks of each are read.
const CHECKS: usize = 100;

/// A repository on GitHub, by names that can stand in a question as they are.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Repo {
    pub host: String,
    pub owner: String,
    pub name: String,
}

impl Repo {
    /// The one a remote's url names. None when it isn't on GitHub, or has a name GitHub gives
    /// nothing.
    pub fn of_url(url: &str) -> Option<Repo> {
        let (host, path) = crate::machines::clone::host_and_path(url.trim())?;
        let host = host.to_ascii_lowercase();
        // `ssh.github.com`, and the `github.com-work` people give a second key in their SSH
        // settings, are GitHub itself. A company's own server is `github.` something.
        let host = if host == "ssh.github.com" || host.starts_with("github.com-") {
            "github.com".to_string()
        } else {
            host
        };
        if !host.starts_with("github.") || !plain(&host) {
            return None;
        }
        let path = path.trim_end_matches('/');
        let (owner, name) = path.strip_suffix(".git").unwrap_or(path).split_once('/')?;
        (plain(owner) && plain(name)).then(|| Repo {
            host,
            owner: owner.into(),
            name: name.into(),
        })
    }

    pub fn url(&self, number: u64) -> String {
        format!("{}{number}", self.pulls_url())
    }

    /// The address of each of its pull requests, up to the number.
    pub fn pulls_url(&self) -> String {
        format!("https://{}/{}/{}/pull/", self.host, self.owner, self.name)
    }

    /// A pull request's own key in the list (`acme/web#128`).
    pub fn key(&self, number: u64) -> String {
        let host = match self.host.as_str() {
            "github.com" => String::new(),
            host => format!("{host}/"),
        };
        format!("{host}{}/{}#{number}", self.owner, self.name)
    }
}

/// A name that stands in a question and an address as it is.
fn plain(s: &str) -> bool {
    !s.is_empty()
        && s != "."
        && s != ".."
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mergeable {
    Yes,
    Conflicts,
    /// GitHub is still working it out, or didn't say.
    #[default]
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Review {
    Approved,
    ChangesRequested,
    Required,
    #[default]
    None,
}

/// How a pull request's checks stand, counted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Checks {
    pub passed: u32,
    pub left: u32,
    pub failed: u32,
    pub cancelled: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Pull {
    pub number: u64,
    pub title: String,
    pub draft: bool,
    /// When it last changed, or closed (unix ms).
    pub at: i64,
    pub mergeable: Mergeable,
    /// GitHub would merge it now: nothing it asks for is missing (`CLEAN`).
    pub clean: bool,
    pub review: Review,
    /// The people asked to review it who haven't yet.
    pub asked: Vec<String>,
    /// Anyone is, a team too.
    pub asks: bool,
    pub base: String,
    pub head: String,
    pub oid: String,
    /// Its branch is in another repository.
    pub fork: bool,
    pub author: Option<String>,
    /// None: GitHub wouldn't say. All zero: there are none.
    pub checks: Option<Checks>,
    /// Some failed, and GitHub wouldn't say how many.
    pub fails: bool,
    /// Only for one that's closed.
    pub merged: bool,
}

/// A repository's pull requests.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Pulls {
    /// What GitHub calls the repository now, owner and name: it answers to its old names too, and
    /// to any case.
    pub named: Option<(String, String)>,
    pub default_branch: String,
    pub open: Vec<Pull>,
    /// How many are open, listed or not.
    pub open_count: u32,
    /// Something about an open one is missing (this login may not read the checks): one that waits
    /// for the user may not be known as that.
    pub gaps: bool,
    /// Some that are open were given as nothing at all.
    pub lost: bool,
    pub closed: Vec<Pull>,
    /// All that are closed were given.
    pub closed_whole: bool,
}

impl Pulls {
    /// All that are open were given.
    pub fn whole(&self) -> bool {
        self.open_count as usize <= self.open.len()
    }
}

/// Why there's nothing about one repository.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// It isn't there, or this login may not see it: GitHub doesn't say which.
    NoAccess,
    /// `gh` has no login for its host.
    SignedOut,
    Other,
}

/// How much of GitHub's hourly limit is left.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rate {
    pub limit: u64,
    pub left: u64,
    pub reset_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Answer {
    /// Who `gh` is signed in as.
    pub viewer: Option<String>,
    pub rate: Option<Rate>,
    /// One for each repository asked about, in that order.
    pub repos: Vec<Result<Pulls, Refused>>,
}

/// The names of a pull request's failed checks, by what it was asked about.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Failed {
    /// The commit they ran on.
    pub oid: String,
    pub names: Vec<String>,
    /// How many were cancelled, those that only sum up a cancelled run with them.
    pub cancelled: u32,
    /// Every check was read, so there are no more failed ones than `names`.
    pub whole: bool,
}

const COUNTS: &str = "commits(last:1){nodes{commit{statusCheckRollup{state contexts(first:1){\
    checkRunCountsByState{state count}statusContextCountsByState{state count}}}}}}";

/// The question for `repos`.
fn question(repos: &[Repo]) -> String {
    let mut q = String::from("{rateLimit{limit remaining resetAt}viewer{login}");
    for (i, r) in repos.iter().enumerate() {
        let _ = write!(
            q,
            "r{i}:repository(owner:\"{}\",name:\"{}\"){{nameWithOwner defaultBranchRef{{name}}\
             open:pullRequests(states:OPEN,first:{OPEN},orderBy:{{field:UPDATED_AT,direction:DESC}}){{totalCount \
             nodes{{number title isDraft updatedAt mergeable mergeStateStatus reviewDecision baseRefName headRefName \
             headRefOid isCrossRepository author{{login}}\
             reviewRequests(first:20){{totalCount nodes{{requestedReviewer{{...on User{{login}}}}}}}}{COUNTS}}}}}\
             closed:pullRequests(states:[CLOSED,MERGED],first:{CLOSED},orderBy:{{field:UPDATED_AT,direction:DESC}}){{\
             nodes{{number title state closedAt baseRefName headRefName headRefOid isCrossRepository \
             author{{login}}}}}}}}",
            r.owner, r.name
        );
    }
    q.push('}');
    q
}

/// The question for the checks of these pull requests, each with its repository.
fn names_question(pulls: &[(Repo, u64)]) -> String {
    let mut q = String::from("{rateLimit{limit remaining resetAt}");
    for (i, (r, number)) in pulls.iter().enumerate() {
        let _ = write!(
            q,
            "n{i}:repository(owner:\"{}\",name:\"{}\"){{pullRequest(number:{number}){{commits(last:1){{nodes{{commit{{oid \
             statusCheckRollup{{contexts(first:{CHECKS}){{nodes{{\
             ...on CheckRun{{name status conclusion startedAt completedAt detailsUrl}}\
             ...on StatusContext{{context state targetUrl startedAt:createdAt}}}}}}}}}}}}}}}}}}",
            r.owner, r.name
        );
    }
    q.push('}');
    q
}

/// Ask `question` of GitHub at `host`, with the `gh` at `gh_path` or the login PATH's. An answer
/// with holes in it is one: `gh` calls it a failure, and prints it all the same.
fn ask(gh_path: Option<&Path>, host: &str, question: &str) -> Result<Value, GhFailure> {
    let mut gh =
        pr_card::gh_with(gh_path, trek_core::paths::home().as_path()).ok_or(GhFailure::NoGh)?;
    gh.args(["api", "graphql", "--hostname", host, "-f"])
        .arg(format!("query={question}"));
    let out = pr_card::gh_output(gh, pr_card::GH_WAIT).map_err(|e| match e.kind() {
        std::io::ErrorKind::TimedOut => GhFailure::Offline,
        _ => GhFailure::Other,
    })?;
    let answer: Value = serde_json::from_slice(&out.stdout).unwrap_or_default();
    if errors(&answer).any(|e| e["type"] == "RATE_LIMITED") {
        return Err(GhFailure::RateLimited);
    }
    if answer["data"].is_object() {
        return Ok(answer);
    }
    Err(
        match pr_card::gh_failure(&String::from_utf8_lossy(&out.stderr)) {
            // It's about a list, not one that's gone.
            GhFailure::Gone => GhFailure::Other,
            failure => failure,
        },
    )
}

fn errors(answer: &Value) -> impl Iterator<Item = &Value> {
    answer["errors"].as_array().into_iter().flatten()
}

/// The pull requests of `repos`, which are all at one host.
pub fn fetch(gh_path: Option<&Path>, repos: &[Repo]) -> Result<Answer, GhFailure> {
    let host = repos.first().map_or("github.com", |r| &r.host);
    let answer = ask(gh_path, host, &question(repos))?;
    Ok(read(&answer, repos.len()))
}

/// The names of the failed checks of `pulls`, which are all at one host: one for each, None where
/// GitHub didn't say.
pub fn fetch_names(
    gh_path: Option<&Path>,
    pulls: &[(Repo, u64)],
) -> Result<(Vec<Option<Failed>>, Option<Rate>), GhFailure> {
    let host = pulls.first().map_or("github.com", |(r, _)| &r.host);
    let answer = ask(gh_path, host, &names_question(pulls))?;
    let dir = trek_core::paths::home();
    let run_cancelled = pr_card::cancelled::ask_gh(gh_path, dir.as_path());
    let names = pulls.iter().enumerate().map(|(i, (repo, number))| {
        let commit =
            &answer["data"][format!("n{i}")]["pullRequest"]["commits"]["nodes"][0]["commit"];
        let nodes = commit["statusCheckRollup"]["contexts"]["nodes"].as_array()?;
        Some(Failed {
            oid: words(&commit["oid"]),
            ..failed(&repo.url(*number), nodes, &run_cancelled)
        })
    });
    Ok((names.collect(), rate(&answer)))
}

/// Which of a pull request's checks failed, as its card tells them.
fn failed(
    url: &str,
    nodes: &[Value],
    run_cancelled: pr_card::cancelled::RunCancelled<'_>,
) -> Failed {
    let checks: Vec<CheckJson> = nodes
        .iter()
        .filter_map(|node| {
            // What isn't there yet (a conclusion, an end) is null.
            let node: serde_json::Map<String, Value> = node
                .as_object()?
                .iter()
                .filter(|(_, v)| !v.is_null())
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect();
            serde_json::from_value(Value::Object(node)).ok()
        })
        .collect();
    let told = pr_card::cancelled::checks(url, &checks, run_cancelled);
    let fails = |state: CheckState| state == CheckState::Fail;
    Failed {
        names: told
            .iter()
            .filter(|(c, _)| fails(c.state))
            .map(|(c, _)| c.name.clone())
            .collect(),
        cancelled: told.iter().filter(|(c, _)| c.cancelled).count() as u32,
        whole: nodes.len() < CHECKS && checks.len() == nodes.len(),
        ..Default::default()
    }
}

fn rate(answer: &Value) -> Option<Rate> {
    let r = &answer["data"]["rateLimit"];
    Some(Rate {
        limit: r["limit"].as_u64().filter(|n| *n > 0)?,
        left: r["remaining"].as_u64()?,
        reset_at: time(&r["resetAt"]),
    })
}

fn time(v: &Value) -> i64 {
    v.as_str().map_or(0, pr_card::unix_ms)
}

fn words(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_string()
}

/// The answer to [`question`] about `count` repositories.
pub fn read(answer: &Value, count: usize) -> Answer {
    let data = &answer["data"];
    // Which repositories something is missing from, and whether it's the whole of it. (Of the closed
    // ones it's no matter.)
    let mut missing: HashMap<String, bool> = HashMap::new();
    for e in errors(answer).filter(|e| e["path"][1] != "closed") {
        if let Some(of) = e["path"][0].as_str() {
            let no_access = matches!(e["type"].as_str(), Some("NOT_FOUND" | "FORBIDDEN"));
            *missing.entry(of.to_string()).or_default() |= no_access;
        }
    }
    Answer {
        viewer: data["viewer"]["login"].as_str().map(str::to_string),
        rate: rate(answer),
        repos: (0..count)
            .map(|i| {
                let id = format!("r{i}");
                let gap = missing.get(&id).copied();
                match &data[&id] {
                    repo if repo["open"]["nodes"].is_array() => Ok(pulls(repo, gap.is_some())),
                    // There, and its pull requests weren't given: not the same as none.
                    repo if repo["open"].is_object() => Err(Refused::Other),
                    _ if gap == Some(true) => Err(Refused::NoAccess),
                    _ => Err(Refused::Other),
                }
            })
            .collect(),
    }
}

fn pulls(repo: &Value, gaps: bool) -> Pulls {
    let nodes = |of: &str| {
        let nodes = repo[of]["nodes"].as_array().cloned().unwrap_or_default();
        nodes.into_iter().filter(|n| n["number"].is_u64())
    };
    let open: Vec<Pull> = nodes("open").map(|n| open_pull(&n, gaps)).collect();
    let lost = (repo["open"]["nodes"].as_array()).is_some_and(|n| n.len() > open.len());
    let named = (repo["nameWithOwner"].as_str())
        .and_then(|n| n.split_once('/'))
        .filter(|(owner, name)| plain(owner) && plain(name));
    Pulls {
        named: named.map(|(owner, name)| (owner.into(), name.into())),
        closed_whole: (repo["closed"]["nodes"].as_array())
            .is_some_and(|n| n.len() < CLOSED && n.iter().all(|n| n["number"].is_u64())),
        default_branch: words(&repo["defaultBranchRef"]["name"]),
        open_count: repo["open"]["totalCount"]
            .as_u64()
            .map_or(u32::MAX, |n| n.min(u32::MAX as u64) as u32),
        gaps: gaps || lost || open.iter().any(|p| p.checks.is_none()),
        lost,
        open,
        closed: nodes("closed")
            .map(|n| Pull {
                merged: n["state"] == "MERGED",
                at: time(&n["closedAt"]),
                ..either(&n)
            })
            .collect(),
    }
}

/// What's asked of open and closed ones alike.
fn either(n: &Value) -> Pull {
    Pull {
        number: n["number"].as_u64().unwrap_or_default(),
        title: words(&n["title"]),
        base: words(&n["baseRefName"]),
        head: words(&n["headRefName"]),
        oid: words(&n["headRefOid"]),
        // Not said: not taken for one of the repository's own branches.
        fork: n["isCrossRepository"].as_bool().unwrap_or(true),
        author: n["author"]["login"].as_str().map(str::to_string),
        ..Default::default()
    }
}

fn open_pull(n: &Value, gaps: bool) -> Pull {
    let asked = &n["reviewRequests"];
    let rollup = &n["commits"]["nodes"][0]["commit"]["statusCheckRollup"];
    let checks = match rollup {
        // None there are, or none this login may see.
        Value::Null => (!gaps).then(Checks::default),
        rollup => counts(rollup),
    };
    let none_counted = checks.is_none_or(|c| c.failed + c.cancelled == 0);
    Pull {
        draft: n["isDraft"].as_bool().unwrap_or(false),
        at: time(&n["updatedAt"]),
        mergeable: match n["mergeable"].as_str() {
            Some("MERGEABLE") => Mergeable::Yes,
            Some("CONFLICTING") => Mergeable::Conflicts,
            _ => Mergeable::Unknown,
        },
        clean: matches!(n["mergeStateStatus"].as_str(), Some("CLEAN" | "HAS_HOOKS")),
        review: match n["reviewDecision"].as_str() {
            Some("APPROVED") => Review::Approved,
            Some("CHANGES_REQUESTED") => Review::ChangesRequested,
            Some("REVIEW_REQUIRED") => Review::Required,
            _ => Review::None,
        },
        asked: asked["nodes"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|r| Some(r["requestedReviewer"]["login"].as_str()?.to_string()))
            .collect(),
        asks: asked["totalCount"].as_u64().unwrap_or(0) > 0,
        fails: none_counted && matches!(rollup["state"].as_str(), Some("FAILURE" | "ERROR")),
        checks,
        ..either(n)
    }
}

/// Counted as the card does: a check that was skipped is neither. None when either kind's counts are
/// missing (GitHub gives both, of noughts where there are none).
fn counts(rollup: &Value) -> Option<Checks> {
    let mut c = Checks::default();
    let contexts = &rollup["contexts"];
    for of in ["checkRunCountsByState", "statusContextCountsByState"] {
        for s in contexts[of].as_array()? {
            let n = s["count"].as_u64().unwrap_or(0).min(u32::MAX as u64) as u32;
            let sum = match s["state"].as_str().unwrap_or_default() {
                "SUCCESS" | "NEUTRAL" => &mut c.passed,
                "SKIPPED" => continue,
                "CANCELLED" => &mut c.cancelled,
                "QUEUED" | "PENDING" | "WAITING" | "REQUESTED" | "IN_PROGRESS" | "EXPECTED"
                | "COMPLETED" => &mut c.left,
                _ => &mut c.failed,
            };
            *sum = sum.saturating_add(n);
        }
    }
    // A check that's asked for and hasn't begun is in no count.
    if c.left == 0 && matches!(rollup["state"].as_str(), Some("PENDING" | "EXPECTED")) {
        c.left = 1;
    }
    Some(c)
}

#[cfg(test)]
#[path = "github_tests.rs"]
mod tests;
