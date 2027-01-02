use super::*;
use serde_json::json;

fn repo(name: &str) -> Repo {
    Repo {
        host: "github.com".into(),
        owner: "acme".into(),
        name: name.into(),
    }
}

#[test]
fn a_repository_is_known_by_its_remote_and_only_on_github() {
    for url in [
        "https://github.com/acme/web.git",
        "https://token@github.com/acme/web",
        "git@github.com:acme/web.git",
        "ssh://git@ssh.github.com:443/acme/web.git",
        "git@github.com-work:acme/web.git",
    ] {
        assert_eq!(Repo::of_url(url), Some(repo("web")), "{url}");
    }
    let own = Repo::of_url("git@github.acme.example:acme/web.git").unwrap();
    assert_eq!(own.key(3), "github.acme.example/acme/web#3");
    assert_eq!(own.url(3), "https://github.acme.example/acme/web/pull/3");
    // A company's own, whatever it's called: its names are never asked of GitHub itself.
    for host in [
        "github.company.com",
        "github.com.example",
        "github.comet.example",
    ] {
        let own = Repo::of_url(&format!("git@{host}:acme/web.git")).unwrap();
        assert_eq!(own.host, host);
    }
    for url in [
        "https://gitlab.com/acme/web.git",
        "https://example.com/github.com/web.git",
        "https://github.com/acme",
        "https://github.com/acme/web/more",
        "https://github.com/acme/we\"b){x}",
        "https://github.com/../web",
        "/Users/someone/web.git",
    ] {
        assert_eq!(Repo::of_url(url), None, "{url}");
    }
}

#[test]
fn the_questions_are_written_out_whole() {
    let q = question(&[repo("web"), repo("api")]);
    let count = |c: char| q.matches(c).count();
    assert_eq!(count('{'), count('}'), "{q}");
    assert_eq!(count('('), count(')'));
    assert!(q.contains("r1:repository(owner:\"acme\",name:\"api\")"));
    let q = names_question(&[(repo("web"), 7)]);
    assert_eq!(q.matches('{').count(), q.matches('}').count(), "{q}");
    assert!(q.contains("pullRequest(number:7)"));
}

fn node(number: u64) -> Value {
    json!({
        "number": number, "title": "One", "isDraft": false, "updatedAt": "2027-01-01T10:00:00Z",
        "mergeable": "MERGEABLE", "mergeStateStatus": "CLEAN", "reviewDecision": "APPROVED",
        "baseRefName": "main", "headRefName": "one", "headRefOid": "a1", "isCrossRepository": false,
        "author": {"login": "me"},
        "reviewRequests": {"totalCount": 1, "nodes": [{"requestedReviewer": {"login": "you"}}]},
        "commits": {"nodes": [{"commit": {"statusCheckRollup": {"state": "PENDING", "contexts": {
            "checkRunCountsByState": [{"state": "SUCCESS", "count": 4}, {"state": "SKIPPED", "count": 9},
                {"state": "TIMED_OUT", "count": 1}, {"state": "CANCELLED", "count": 2}, {"state": "QUEUED", "count": 3}],
            "statusContextCountsByState": [{"state": "SUCCESS", "count": 1}, {"state": "EXPECTED", "count": 1}]
        }}}}]}
    })
}

fn answer(nodes: Vec<Value>, errors: Value) -> Value {
    json!({
        "data": {
            "rateLimit": {"limit": 5000, "remaining": 4000, "resetAt": "2027-01-01T11:00:00Z"},
            "viewer": {"login": "me"},
            "r0": {"nameWithOwner": "acme/web-app", "defaultBranchRef": {"name": "main"}, "open": {"totalCount": nodes.len() + 1, "nodes": nodes},
                "closed": {"nodes": [{"number": 2, "title": "Two", "state": "MERGED", "closedAt": "2027-01-01T09:00:00Z",
                    "baseRefName": "main", "headRefName": "two", "headRefOid": "b", "isCrossRepository": false, "author": null}]}},
            "r1": null,
        },
        "errors": errors,
    })
}

#[test]
fn an_answer_is_read_and_its_checks_counted() {
    let gone = json!([{"type": "NOT_FOUND", "path": ["r1"], "message": "Could not resolve"}]);
    let read = read(&answer(vec![node(1)], gone), 2);
    assert_eq!(read.viewer.as_deref(), Some("me"));
    assert_eq!(read.rate.map(|r| (r.limit, r.left)), Some((5000, 4000)));
    let pulls = read.repos[0].as_ref().unwrap();
    assert!(!pulls.whole(), "one more is open than was given");
    assert!(pulls.closed_whole);
    assert_eq!(pulls.named, Some(("acme".into(), "web-app".into())));
    let p = &pulls.open[0];
    assert_eq!(
        p.checks,
        Some(Checks {
            passed: 5,
            left: 4,
            failed: 1,
            cancelled: 2
        })
    );
    assert_eq!((p.mergeable, p.clean), (Mergeable::Yes, true));
    assert_eq!(
        (p.asked.as_slice(), p.asks),
        (&["you".to_string()][..], true)
    );
    assert!(pulls.closed[0].merged && pulls.closed[0].author.is_none());
    assert_eq!(read.repos[1], Err(Refused::NoAccess));
}

#[test]
fn what_github_leaves_out_stays_unknown() {
    let mut bare = node(1);
    bare["commits"]["nodes"][0]["commit"]["statusCheckRollup"] = Value::Null;
    bare["mergeable"] = "UNKNOWN".into();
    bare["isCrossRepository"] = Value::Null;
    // No checks there are, when nothing was refused.
    let whole = read(&answer(vec![bare.clone()], Value::Null), 1);
    let p = &whole.repos[0].as_ref().unwrap().open[0];
    assert_eq!(p.checks, Some(Checks::default()));
    assert_eq!(p.mergeable, Mergeable::Unknown);
    assert!(p.fork, "not taken for the repository's own branch");
    // This login may not read them.
    let refused = json!([{"type": "FORBIDDEN", "path": ["r0", "open", "nodes", 0, "commits"]}]);
    let gaps = read(&answer(vec![bare], refused), 1);
    assert_eq!(gaps.repos[0].as_ref().unwrap().open[0].checks, None);
    assert_eq!(
        read(&json!({"data": {"r0": null}}), 1).repos[0],
        Err(Refused::Other)
    );
}

#[test]
fn a_check_that_only_sums_up_a_cancelled_run_is_not_named() {
    let link = |job: u32| format!("https://github.com/acme/web/actions/runs/9/job/{job}");
    let nodes = [
        json!({"name": "test", "status": "COMPLETED", "conclusion": "CANCELLED", "detailsUrl": link(1),
            "startedAt": "2027-01-01T10:00:00Z", "completedAt": "2027-01-01T10:05:00Z"}),
        json!({"name": "all green", "status": "COMPLETED", "conclusion": "FAILURE", "detailsUrl": link(2),
            "startedAt": "2027-01-01T10:05:10Z", "completedAt": "2027-01-01T10:05:20Z"}),
        json!({"name": "docs", "status": "IN_PROGRESS", "conclusion": null, "detailsUrl": null,
            "startedAt": "2027-01-01T10:00:00Z", "completedAt": null}),
    ];
    let url = "https://github.com/acme/web/pull/1";
    let of_run = failed(url, &nodes, &|_| Some(true));
    assert_eq!(
        (of_run.names.len(), of_run.cancelled, of_run.whole),
        (0, 2, true)
    );
    let real = failed(url, &nodes, &|_| Some(false));
    assert_eq!(real.names, ["all green"]);
}

#[test]
fn a_gh_that_does_not_answer_is_stopped() {
    use std::time::{Duration, Instant};
    // One that goes on and on, and one that's done but left something behind that holds its output.
    for (does, wait) in [("sleep", 50), ("leave", 3_000)] {
        let mut slow = trek_core::procs::command(trek_test_fixtures::bin("fixture"));
        slow.args([does, "30"]);
        let began = Instant::now();
        let why = pr_card::gh_output(slow, Duration::from_millis(wait))
            .unwrap_err()
            .kind();
        assert_eq!(why, std::io::ErrorKind::TimedOut, "{does}");
        assert!(began.elapsed() < Duration::from_secs(20), "{does}");
    }
}

#[test]
fn checks_that_were_not_counted_are_not_taken_for_none() {
    let counted = |state: &str, kind: &str, counts: Value| {
        let mut n = node(1);
        let rollup = &mut n["commits"]["nodes"][0]["commit"]["statusCheckRollup"];
        rollup["state"] = state.into();
        rollup["contexts"][kind] = counts;
        let read = read(&answer(vec![n], Value::Null), 1);
        let pulls = read.repos[0].as_ref().unwrap();
        (pulls.open[0].checks, pulls.open[0].fails, pulls.gaps)
    };
    let runs = "checkRunCountsByState";
    assert_eq!(counted("FAILURE", runs, Value::Null), (None, true, true));
    // All good as far as GitHub says: not for this to be sure of.
    assert_eq!(counted("SUCCESS", runs, Value::Null), (None, false, true));
    let of_status = "statusContextCountsByState";
    assert_eq!(
        counted("FAILURE", of_status, Value::Null),
        (None, true, true)
    );
    // Counted whole: a failure that's only a cancelled run is that.
    let cancelled = json!([{"state": "CANCELLED", "count": 2}]);
    let (checks, fails, gaps) = counted("FAILURE", runs, cancelled);
    assert_eq!(checks.map(|c| (c.failed, c.cancelled)), Some((0, 2)));
    assert!(!fails && !gaps);
}

#[test]
fn a_list_github_did_not_give_is_not_an_empty_one() {
    let mut none = answer(vec![], Value::Null);
    none["data"]["r0"]["open"] = json!({"totalCount": 3, "nodes": null});
    assert_eq!(read(&none, 1).repos[0], Err(Refused::Other));
    // One of them is missing: the others are there, and it's known that something isn't.
    let error =
        |list: &str| json!([{"type": "SERVICE_UNAVAILABLE", "path": ["r0", list, "nodes", 1]}]);
    let gaps = |list: &str| {
        let mut part = answer(vec![node(1)], error(list));
        part["data"]["r0"][list]["nodes"] = json!([node(1), null]);
        let pulls = read(&part, 1).repos[0].clone().unwrap();
        (pulls.open.len(), pulls.gaps, pulls.lost)
    };
    assert_eq!(gaps("open"), (1, true, true));
    assert_eq!(gaps("closed"), (1, false, false));
    // Nor does GitHub have to say why.
    let silent = read(&answer(vec![node(1), Value::Null], Value::Null), 1);
    assert!(silent.repos[0].as_ref().unwrap().lost);
    let mut closed = answer(vec![], Value::Null);
    closed["data"]["r0"]["closed"]["nodes"] = json!([null]);
    assert!(!read(&closed, 1).repos[0].as_ref().unwrap().closed_whole);
}

#[test]
fn the_names_of_what_failed_outlive_one_that_was_only_cancelled() {
    let checks = Checks {
        passed: 1,
        left: 0,
        failed: 2,
        cancelled: 0,
    };
    let pull = Pull {
        number: 7,
        oid: "a1".into(),
        checks: Some(checks),
        ..Default::default()
    };
    let failed = Failed {
        oid: "a1".into(),
        names: vec!["clippy".into()],
        cancelled: 1,
        whole: true,
    };
    let reading = super::super::Reading::with(pull, failed);
    let told = &reading.told(0).open[0];
    assert_eq!(told.checks.map(|c| (c.failed, c.cancelled)), Some((1, 1)));
    assert_eq!(reading.failing(7), ["clippy"]);
}

#[test]
fn one_merged_while_an_older_answer_is_on_its_way_is_looked_at_again() {
    let repo = repo("web");
    let given = || Pulls {
        open: vec![Pull {
            number: 4,
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut list = super::super::PullList::default();
    let next = |list: &super::super::PullList| list.read[&repo].next_at;
    list.keep(&repo, Ok(given()), 1_000);
    assert!(next(&list) > 1_000);
    list.reading = true;
    list.moved("https://github.com/acme/web/pull/4");
    list.keep(&repo, Ok(given()), 2_000);
    assert_eq!(next(&list), 0);
    // The one after that was asked for since.
    list.keep(&repo, Ok(given()), 3_000);
    assert!(next(&list) > 3_000);
}
