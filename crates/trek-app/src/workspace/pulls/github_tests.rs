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

#[cfg(unix)]
#[test]
fn a_gh_that_does_not_answer_is_stopped() {
    let wait = std::time::Duration::from_millis(50);
    let mut slow = trek_core::procs::command("sleep");
    slow.arg("30");
    let began = std::time::Instant::now();
    let why = pr_card::gh_output(slow, wait).unwrap_err().kind();
    assert_eq!(why, std::io::ErrorKind::TimedOut);
    assert!(began.elapsed() < std::time::Duration::from_secs(20));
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
        names: vec!["clippy".into()],
        cancelled: 1,
        whole: true,
    };
    let reading = super::super::Reading::with(pull, failed);
    let told = &reading.told().open[0];
    assert_eq!(told.checks.map(|c| (c.failed, c.cancelled)), Some((1, 1)));
    assert_eq!(reading.failing(7), ["clippy"]);
}
