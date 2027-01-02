//! Which of a pull request's checks were cancelled, from what `statusCheckRollup` says of each.
//!
//! When a workflow run is cancelled, its last job often runs all the same (`if: always()`), to sum
//! the others up, and ends as a failure, as may the commit status it sets. Nothing is broken, so
//! those count as cancelled too: a failure that began in the minutes after the last job of the same
//! run was cancelled, with nothing else in it still at work. GitHub calls a job cancelled as well when it ran out of time, or when another
//! of its matrix failed, and those are real, so the job is asked for GitHub's note on it, which says
//! who or what cancelled the run ([`ask_gh`]). A check that can't be told apart (no times, no run,
//! another run's, no answer) stays a failure.

use super::{Check, CheckJson, CheckState, check, gh_with, unix_ms};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};

/// How soon after a cancellation a check that sums it up begins: it waits only for a runner. Past
/// this it's more likely a job someone ran again by itself, whose failure is its own.
const SUMS_UP_WITHIN_MS: i64 = 5 * 60_000;

/// The repository a link goes into, `<host>/<owner>/<repo>` in lower case.
fn repo_of(link: &str) -> Option<String> {
    let mut parts = link.strip_prefix("https://")?.split(['/', '?', '#']);
    let of = [parts.next()?, parts.next()?, parts.next()?];
    (!of.contains(&"")).then(|| of.join("/").to_lowercase())
}

impl CheckJson {
    /// The GitHub Actions run of `repo` it belongs to, by its link. Any app can post a check with a
    /// link of its own, so one that goes to another host or repository counts for nothing: GitHub
    /// is never asked about it, let alone a stranger's server.
    pub(super) fn run(&self, repo: &str) -> Option<u64> {
        let link = self.url().filter(|l| repo_of(l).as_deref() == Some(repo))?;
        let (_, rest) = link.split_once("/actions/runs/")?;
        rest.split(['/', '?', '#']).next()?.parse().ok()
    }

    fn cancelled(&self) -> bool {
        self.conclusion == "CANCELLED"
    }

    /// A commit status, not a check run: it has one time, when it was set, and no job of its own.
    fn is_status(&self) -> bool {
        !self.state.is_empty()
    }

    fn failed(&self) -> bool {
        matches!(self.state.as_str(), "FAILURE" | "ERROR")
            || (self.status == "COMPLETED" && self.conclusion == "FAILURE")
    }
}

/// Whether the cancelled job at this link was cancelled with its run, by GitHub's notes on it.
/// `None`: it has none (it never started), or there's no answer.
pub(crate) type RunCancelled<'a> = &'a dyn Fn(&str) -> Option<bool>;

/// How many of a run's cancelled jobs are asked for notes before it's left a failure.
const ASK_AT_MOST: usize = 3;

/// GitHub's note on a job whose run was cancelled, by someone or by a newer run of its concurrency
/// group. "The operation was canceled." isn't one: a job out of time has it too.
fn says_run_cancelled(notes: &str) -> bool {
    notes.lines().any(|l| {
        l.starts_with("The run was canceled by") || l.starts_with("Canceling since a higher")
    })
}

/// `gh api`'s arguments for the notes on the job at `link`
/// (`https://<host>/<owner>/<repo>/actions/runs/<run>/job/<job>`).
fn notes_args(link: &str) -> Option<[String; 6]> {
    let mut parts = link.strip_prefix("https://")?.split(['/', '?', '#']);
    let (host, owner, repo) = (parts.next()?, parts.next()?, parts.next()?);
    let job: u64 = match [parts.next()?, parts.next()?, parts.next()?, parts.next()?] {
        ["actions", "runs", _, "job"] => parts.next()?.parse().ok()?,
        _ => return None,
    };
    Some([
        "api".into(),
        format!("repos/{owner}/{repo}/check-runs/{job}/annotations"),
        "--hostname".into(),
        host.into(),
        "--jq".into(),
        ".[].message".into(),
    ])
}

/// The `gh` asked (none: the login PATH's) and the job's link.
type Asked = (Option<PathBuf>, String);

/// What GitHub said of a job. A finished job's notes don't change, so each is asked for once.
static SAID: LazyLock<Mutex<HashMap<Asked, bool>>> = LazyLock::new(Mutex::default);

/// A [`RunCancelled`] that asks GitHub, with the `gh` at `gh_path` or the login PATH's.
pub(crate) fn ask_gh<'a>(
    gh_path: Option<&'a Path>,
    dir: &'a Path,
) -> impl Fn(&str) -> Option<bool> + 'a {
    move |link| {
        let key = (gh_path.map(Path::to_path_buf), link.to_string());
        if let Some(said) = SAID.lock().ok().and_then(|s| s.get(&key).copied()) {
            return Some(said);
        }
        let notes = notes_args(link)
            .and_then(|args| {
                let mut gh = gh_with(gh_path, dir)?;
                gh.args(args);
                super::gh_output(gh, super::GH_WAIT).ok()
            })
            .filter(|out| out.status.success())
            .map(|out| String::from_utf8_lossy(&out.stdout).into_owned())
            .filter(|notes| !notes.trim().is_empty())?;
        let said = says_run_cancelled(&notes);
        if let Ok(mut s) = SAID.lock() {
            s.insert(key, said);
        }
        Some(said)
    }
}

/// `j` failed only because it sums up a run that was cancelled.
fn sums_up(repo: &str, list: &[CheckJson], j: &CheckJson, run_cancelled: RunCancelled) -> bool {
    let Some(run) = j.run(repo).filter(|_| j.failed()) else {
        return false;
    };
    let times = |o: &CheckJson| (unix_ms(&o.started), unix_ms(&o.completed));
    let jobs = || {
        list.iter()
            .filter(move |o| !o.is_status() && o.run(repo) == Some(run))
    };
    let mut stopped: Vec<&CheckJson> = jobs().filter(|o| o.cancelled()).collect();
    let ends = stopped.iter().map(|o| times(o).1);
    // One that doesn't say when it ended leaves the rest in doubt.
    let (Some(first), Some(last)) = (ends.clone().min(), ends.max()) else {
        return false;
    };
    let began = times(j).0;
    if first == 0 || began <= last || began - last > SUMS_UP_WITHIN_MS {
        return false;
    }
    // A job can be cancelled in a run that goes on (its own concurrency group has a newer one):
    // another still at work past the cancellation, or waiting, says this one did.
    let goes_on = jobs()
        .filter(|o| !std::ptr::eq(*o, j) && o.conclusion != "SKIPPED")
        .any(|o| {
            let (from, to) = times(o);
            from <= last && (to == 0 || to > began)
        });
    if goes_on {
        return false;
    }
    // The latest that ran has a note; one cancelled before it started may have none.
    stopped.sort_by_key(|o| {
        let (from, to) = times(o);
        std::cmp::Reverse((to > from, to))
    });
    stopped
        .iter()
        .filter_map(|o| o.url())
        .take(ASK_AT_MOST)
        .find_map(run_cancelled)
        .unwrap_or(false)
}

/// A newer run of the same workflow has this check again, so a cancelled one says nothing any more
/// (a push or a label that started the workflow over).
fn superseded(repo: &str, list: &[CheckJson], j: &CheckJson) -> bool {
    let Some(run) = j.run(repo).filter(|_| !j.is_status()) else {
        return false;
    };
    list.iter().any(|o| {
        !o.is_status()
            && o.name == j.name
            && o.workflow == j.workflow
            && o.conclusion != "SKIPPED"
            && o.run(repo).is_some_and(|newer| newer > run)
    })
}

/// The checks of `list`, those of the pull request at `pr`, each with what it was read from: what was cancelled marked so, and left
/// out where a newer run took its place.
pub(crate) fn checks<'a>(
    pr: &str,
    list: &'a [CheckJson],
    run_cancelled: RunCancelled,
) -> Vec<(Check, &'a CheckJson)> {
    let repo = repo_of(pr).unwrap_or_default();
    list.iter()
        .filter_map(|j| {
            let mut c = check(j)?;
            if sums_up(&repo, list, j, run_cancelled) {
                c.state = CheckState::Skipped;
                c.cancelled = true;
            }
            (!c.cancelled || !superseded(&repo, list, j)).then_some((c, j))
        })
        .collect()
}

/// The runs of `read`'s cancelled checks, each once, oldest first: what a "Run again" starts over.
pub(crate) fn runs(pr: &str, read: &[(Check, &CheckJson)]) -> Vec<u64> {
    let repo = repo_of(pr).unwrap_or_default();
    let mut runs: Vec<u64> = read
        .iter()
        .filter(|(c, _)| c.cancelled)
        .filter_map(|(_, j)| j.run(&repo))
        .collect();
    runs.sort_unstable();
    runs.dedup();
    runs
}

#[cfg(test)]
mod tests {
    use super::super::{Card, CheckState, Kind, Phase, PrView, failing, pr_from_view};
    use super::*;

    const PR: &str = "https://github.com/acme/web/pull/9";
    const DAY: &str = "2026-12-22T";

    /// A check run as `gh pr view --json statusCheckRollup` gives it; times as `HH:MM:SS`.
    fn job(run: u64, workflow: &str, name: &str, end: &str, from: &str, to: &str) -> String {
        serde_json::json!({
            "__typename": "CheckRun", "workflowName": workflow, "name": name,
            "status": "COMPLETED", "conclusion": end,
            "startedAt": format!("{DAY}{from}Z"), "completedAt": format!("{DAY}{to}Z"),
            "detailsUrl": format!("https://github.com/acme/web/actions/runs/{run}/job/157380324366"),
        })
        .to_string()
    }

    fn status(context: &str, state: &str, at: &str, url: &str) -> String {
        serde_json::json!({
            "__typename": "StatusContext", "context": context, "state": state,
            "startedAt": format!("{DAY}{at}Z"), "targetUrl": url,
        })
        .to_string()
    }

    const LIVE_RUN: &str = "https://github.com/acme/web/actions/runs/62597";

    /// As read when GitHub notes that the run was cancelled.
    fn read(checks: &[String]) -> Card {
        read_when(checks, true)
    }

    fn read_when(checks: &[String], run_cancelled: bool) -> Card {
        let view: PrView = serde_json::from_str(&format!(
            r#"{{"number": 9, "url": "https://github.com/Acme/web/pull/9", "state": "OPEN", "mergeable": "MERGEABLE", "headRefName": "feat",
                "baseRefName": "main", "statusCheckRollup": [{}]}}"#,
            checks.join(",")
        ))
        .unwrap();
        let card = Card {
            kind: Kind::Pr,
            ..Default::default()
        };
        pr_from_view(&card, view, &|_| Some(run_cancelled))
    }

    fn cancelled(card: &Card) -> Vec<&str> {
        let marked = card.checks.iter().filter(|c| c.cancelled);
        marked.map(|c| c.name.as_str()).collect()
    }

    /// A CI run and a Live run cancelled together, each with its summary, and the summary's status.
    fn all_cancelled() -> Vec<String> {
        vec![
            job(62571, "CI", "Plan", "SUCCESS", "04:54:26", "04:54:57"),
            job(62571, "CI", "Audit", "SKIPPED", "04:54:58", "04:54:58"),
            job(62571, "CI", "Clippy", "CANCELLED", "04:54:58", "05:09:30"),
            job(62571, "CI", "Test", "CANCELLED", "05:03:34", "05:09:50"),
            job(62571, "CI", "CI result", "FAILURE", "05:10:07", "05:10:11"),
            job(62597, "Live", "Live", "CANCELLED", "04:59:19", "05:09:47"),
            job(
                62597,
                "Live",
                "Live result",
                "FAILURE",
                "05:09:54",
                "05:09:59",
            ),
            status("Live", "FAILURE", "05:09:56", LIVE_RUN),
            status("Review", "SUCCESS", "04:54:06", ""),
        ]
    }

    #[test]
    fn a_cancelled_runs_summaries_are_cancelled_not_failing() {
        let card = read(&all_cancelled());
        assert!(failing(&card).is_empty(), "{card:?}");
        assert_eq!(
            cancelled(&card),
            ["Clippy", "Test", "CI result", "Live", "Live result", "Live"]
        );
        // Not green, and not ready to merge either.
        assert_eq!(card.phase, Phase::Open);
        assert_eq!(card.step, "6 checks were cancelled");
        assert_eq!(card.chip(), "#9 Checks cancelled");
        assert!(card.checks.iter().all(|c| c.state != CheckState::Fail));
        // The status says it itself, where the workflow sets it so.
        let mut said = all_cancelled();
        said[7] = status("Live", "ERROR", "05:09:56", LIVE_RUN);
        assert!(failing(&read(&said)).is_empty());
    }

    #[test]
    fn a_cancelled_pull_request_can_run_again_by_its_runs() {
        let card = read(&all_cancelled());
        assert_eq!(card.cancelled_runs, [62571, 62597]);
        assert_eq!(super::super::rerun_runs(&card), [62571, 62597]);
        assert_eq!(
            super::super::rerun_args(&card, 62571),
            ["run", "rerun", "62571"],
            "the whole run, as nothing in it failed"
        );
        // A real failure is the agent's to fix, not to run again.
        let mut failed = all_cancelled();
        failed.push(job(62571, "CI", "Fmt", "FAILURE", "04:00:00", "04:01:00"));
        assert!(super::super::rerun_runs(&read(&failed)).is_empty());
        let mut queued = card;
        super::super::rerun_queued(&mut queued);
        assert!(queued.cancelled_runs.is_empty() && cancelled(&queued).is_empty());
    }

    #[test]
    fn one_cancelled_check_is_said_as_one() {
        let card = read(&[job(1, "CI", "Test", "CANCELLED", "04:00:00", "04:10:00")]);
        assert_eq!(
            (card.phase, card.step.as_str()),
            (Phase::Open, "1 check was cancelled")
        );
    }

    #[test]
    fn a_real_failure_before_the_cancellation_still_fails_without_the_summaries() {
        let card = read(&[
            job(
                26101,
                "CI",
                "Test (Windows)",
                "FAILURE",
                "04:01:21",
                "04:13:51",
            ),
            job(
                26101,
                "CI",
                "Test (Linux)",
                "FAILURE",
                "04:01:54",
                "04:08:28",
            ),
            job(26101, "CI", "Clippy", "CANCELLED", "03:58:59", "05:09:40"),
            job(26101, "CI", "CI result", "FAILURE", "05:09:47", "05:09:49"),
        ]);
        assert_eq!(failing(&card), ["Test (Windows)", "Test (Linux)"]);
        assert_eq!(
            card.step,
            "2 of 4 checks failing: Test (Windows), Test (Linux)"
        );
        assert_eq!(card.chip(), "#9 2 checks failing");
    }

    #[test]
    fn a_run_a_newer_one_cancelled_says_nothing_once_the_newer_one_has_its_checks() {
        // GitHub ends a job that never started a second before it began.
        let old = [
            job(
                61617,
                "Live",
                "Live plan",
                "CANCELLED",
                "04:54:02",
                "04:54:03",
            ),
            job(61617, "Live", "Live", "CANCELLED", "04:54:03", "04:54:02"),
            job(
                61617,
                "Live",
                "Live result",
                "FAILURE",
                "04:54:09",
                "04:54:12",
            ),
        ];
        let newer = [
            job(
                62597,
                "Live",
                "Live plan",
                "SUCCESS",
                "04:54:54",
                "04:55:03",
            ),
            job(62597, "Live", "Live", "SUCCESS", "04:55:03", "05:09:29"),
            job(
                62597,
                "Live",
                "Live result",
                "SUCCESS",
                "05:09:40",
                "05:09:45",
            ),
        ];
        let card = read(&[&old[..], &newer[..]].concat());
        assert_eq!((card.phase, card.checks.len()), (Phase::Ready, 3));
        // Another workflow's check of the same name isn't its successor, nor is one that was skipped.
        let other = job(62598, "Nightly", "Live", "SUCCESS", "04:55:03", "05:09:29");
        assert_eq!(cancelled(&read(&[old[1].clone(), other])), ["Live"]);
        let skipped = job(62597, "Live", "Live", "SKIPPED", "04:55:03", "04:55:03");
        assert_eq!(cancelled(&read(&[old[1].clone(), skipped])), ["Live"]);
        // A failure is never replaced this way.
        let failed = job(61617, "Live", "Live", "FAILURE", "04:50:00", "04:52:00");
        assert_eq!(
            failing(&read(&[&[failed][..], &newer[..]].concat())),
            ["Live"]
        );
    }

    #[test]
    fn in_doubt_it_stays_a_failure() {
        let gone = job(7, "CI", "Test", "CANCELLED", "05:00:00", "05:09:30");
        let fails = |j: String, why: &str| {
            assert_eq!(failing(&read(&[gone.clone(), j])).len(), 1, "{why}");
        };
        let link = "https://github.com/acme/web/actions/runs/7";
        // The control: this one is a summary.
        let sums = read(&[gone.clone(), status("s", "FAILURE", "05:09:40", link)]);
        assert!(failing(&sums).is_empty());
        fails(
            r#"{"context": "s", "state": "FAILURE", "targetUrl": "https://github.com/acme/web/actions/runs/7"}"#.into(),
            "a status with no time",
        );
        fails(
            status("s", "FAILURE", "05:09:40", ""),
            "a status with no run",
        );
        fails(
            status("s", "FAILURE", "05:09:40", "https://ci.example.com/7"),
            "a status of something else",
        );
        fails(
            job(8, "CI", "Sum", "FAILURE", "05:09:40", "05:09:42"),
            "another run",
        );
        fails(
            job(7, "CI", "Lint", "FAILURE", "05:09:30", "05:09:42"),
            "it didn't begin after",
        );
        fails(
            job(7, "CI", "Lint", "FAILURE", "05:40:00", "05:42:00"),
            "long after: a job run again by itself",
        );
        fails(
            job(7, "CI", "Lint", "TIMED_OUT", "05:09:40", "05:19:42"),
            "it says why it ended, and it isn't that",
        );
        // The cancelled job doesn't say when.
        let untimed = r#"{"name": "Test", "status": "COMPLETED", "conclusion": "CANCELLED",
            "startedAt": "0001-01-01T00:00:00Z", "completedAt": "0001-01-01T00:00:00Z",
            "detailsUrl": "https://github.com/acme/web/actions/runs/7/job/1"}"#;
        let sum = job(7, "CI", "Sum", "FAILURE", "05:09:40", "05:09:42");
        assert_eq!(failing(&read(&[untimed.into(), sum])), ["Sum"]);
    }

    #[test]
    fn a_job_out_of_time_or_stopped_by_its_matrix_hides_no_failure() {
        // GitHub calls it cancelled, and the summary began right after: only its note tells.
        let timed_out = [
            job(7, "CI", "Lint", "SUCCESS", "11:41:46", "11:45:00"),
            job(7, "CI", "Scripts", "CANCELLED", "11:41:46", "11:57:01"),
            job(7, "CI", "CI result", "FAILURE", "11:57:10", "11:57:13"),
        ];
        assert_eq!(failing(&read_when(&timed_out, false)), ["CI result"]);
        for (notes, run) in [
            ("The run was canceled by @someone.\n", true),
            (
                "Canceling since a higher priority waiting request for ci-9 exists\nThe operation was canceled.\n",
                true,
            ),
            (
                "The job has exceeded the maximum execution time of 15m0s\nThe operation was canceled.\n",
                false,
            ),
            (
                "The strategy configuration was canceled because \"test\" failed\nThe operation was canceled.\n",
                false,
            ),
            ("", false),
        ] {
            assert_eq!(says_run_cancelled(notes), run, "{notes}");
        }
    }

    fn parse(list: &[(&str, &str, &str, &str)]) -> Vec<CheckJson> {
        list.iter()
            .map(|(name, end, from, to)| {
                let mut c: CheckJson =
                    serde_json::from_str(&job(7, "CI", name, end, from, to)).unwrap();
                c.details_url = link(name);
                c
            })
            .collect()
    }

    /// Each job's own link, by its name.
    fn link(name: &str) -> String {
        format!("https://github.com/acme/web/actions/runs/7/job/{name}")
    }

    #[test]
    fn github_is_asked_about_the_last_job_that_ran_and_then_another() {
        let list = parse(&[
            ("early", "CANCELLED", "05:00:00", "05:09:30"),
            ("plan", "CANCELLED", "05:00:00", "05:09:40"),
            // Never started: it ends after the others, and has no note.
            ("never", "CANCELLED", "05:09:41", "05:09:41"),
            ("sum", "FAILURE", "05:09:50", "05:09:52"),
        ]);
        let asked = std::cell::RefCell::new(vec![]);
        let read = |answers: &dyn Fn(&str) -> Option<bool>| {
            asked.borrow_mut().clear();
            checks(PR, &list, &|l| {
                asked.borrow_mut().push(l.to_string());
                answers(l)
            })
            .iter()
            .any(|(c, _)| c.name == "sum" && c.cancelled)
        };
        assert!(read(&|_| Some(true)));
        assert_eq!(*asked.borrow(), [link("plan")]);
        assert!(read(&|l| (l == link("early")).then_some(true)));
        assert_eq!(*asked.borrow(), [link("plan"), link("early")]);
        // A job out of time is an answer; nothing from any of them isn't a yes.
        assert!(!read(&|_| Some(false)));
        assert_eq!(asked.borrow().len(), 1);
        assert!(!read(&|_| None));
        assert_eq!(asked.borrow().len(), 3);

        // An ordinary failure asks nothing.
        let plain = parse(&[("t", "FAILURE", "05:00:00", "05:01:00")]);
        checks(PR, &plain, &|_| panic!("nothing was cancelled"));
        let args = notes_args("https://github.com/acme/web/actions/runs/7/job/42?pr=9").unwrap();
        assert_eq!(args[1], "repos/acme/web/check-runs/42/annotations");
        assert_eq!(args[3], "github.com");
        assert_eq!(
            notes_args("https://github.com/acme/web/actions/runs/7"),
            None
        );
        assert_eq!(notes_args("https://ci.example.com/build/9"), None);
    }

    #[test]
    fn a_link_to_another_host_or_repository_is_never_asked_about() {
        for (from, to) in [
            ("https://github.com/", "https://github.com.example.net/"),
            ("https://github.com/", "https://github.com@example.net/"),
            ("/acme/", "/someone/"),
            ("/web/", "/other/"),
        ] {
            let mut list = parse(&[
                ("test", "CANCELLED", "05:00:00", "05:09:30"),
                ("sum", "FAILURE", "05:09:40", "05:09:42"),
            ]);
            for j in &mut list {
                j.details_url = j.details_url.replace(from, to);
            }
            let read = checks(PR, &list, &|l| panic!("asked about {l}"));
            assert_eq!(read[1].0.state, CheckState::Fail, "{to}");
        }
    }

    #[test]
    fn a_job_cancelled_by_itself_in_a_run_that_goes_on_hides_no_failure() {
        let mut list = parse(&[
            ("preview", "CANCELLED", "05:00:00", "05:09:30"),
            ("build", "SUCCESS", "05:00:00", "05:20:00"),
            ("lint", "FAILURE", "05:11:00", "05:12:00"),
        ]);
        let fails = |list: &[CheckJson]| {
            checks(PR, list, &|_| Some(true))
                .iter()
                .any(|(c, _)| c.state == CheckState::Fail)
        };
        assert!(fails(&list), "build went on");
        // Not started yet.
        (list[1].status, list[1].conclusion) = ("QUEUED".into(), String::new());
        (list[1].started, list[1].completed) = Default::default();
        assert!(fails(&list), "build waits");
        list.remove(1);
        assert!(!fails(&list), "the control: nothing else was at work");
    }

    #[test]
    fn a_card_an_older_trek_kept_reads_and_an_older_trek_reads_this_one() {
        let c: Check = serde_json::from_str(r#"{"name":"t","state":"skipped"}"#).unwrap();
        assert!(!c.cancelled);
        let c = Check {
            name: "t".into(),
            state: CheckState::Skipped,
            cancelled: true,
        };
        // The state stays one it knows.
        let kept = serde_json::to_value(&c).unwrap();
        assert_eq!(kept["state"], "skipped");
        assert_eq!(serde_json::from_value::<Check>(kept).unwrap(), c);
    }
}
