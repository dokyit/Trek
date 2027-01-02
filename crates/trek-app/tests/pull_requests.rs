//! The list of pull requests on a phone, as the computer gives it: what it asks of GitHub and how
//! often, what it tells, and what it says when it can't read them. `gh` is the test fixture copied
//! as `gh`, which answers from files and notes each call.

mod common;

use common::{Trek, make_repo, open, run};
use gpui_kit::TestAppContext;
use serde_json::{Value, json};
use std::path::PathBuf;
use trek_app::workspace::pulls::AGAIN_MS;
use trek_remote as tr;
use trek_remote::PullState;

const MINUTE: i64 = 60_000;

struct Gh {
    dir: PathBuf,
}

impl Gh {
    fn new(name: &str) -> Gh {
        let dir = common::new_project(&format!("gh-pulls-{name}"));
        std::fs::copy(
            trek_test_fixtures::bin("fixture"),
            dir.join(format!("gh{}", std::env::consts::EXE_SUFFIX)),
        )
        .unwrap();
        Gh { dir }
    }

    fn path(&self) -> PathBuf {
        self.dir.join(format!("gh{}", std::env::consts::EXE_SUFFIX))
    }

    /// The next list of each repository: its open and closed pull requests.
    fn says(&self, repos: &[(&[Value], &[Value])]) {
        self.says_with(repos, 4_900, Value::Null);
    }

    fn says_with(&self, repos: &[(&[Value], &[Value])], left: u32, errors: Value) {
        let mut data = json!({
            "rateLimit": {"limit": 5000, "remaining": left, "resetAt": "2100-01-01T00:00:00Z"},
            "viewer": {"login": "sample-me"},
        });
        for (i, (open, closed)) in repos.iter().enumerate() {
            data[format!("r{i}")] = json!({
                "defaultBranchRef": {"name": "main"},
                "open": {"totalCount": open.len(), "nodes": open}, "closed": {"nodes": closed},
            });
        }
        let answer = json!({"data": data, "errors": errors});
        std::fs::write(self.dir.join("graphql.json"), answer.to_string()).unwrap();
    }

    /// What's said of the failed checks of the pull request asked about, which ran on `oid`.
    fn names(&self, oid: &str, names: &[&str]) {
        let nodes: Vec<Value> = (names.iter())
            .map(|n| json!({"name": n, "status": "COMPLETED", "conclusion": "FAILURE"}))
            .collect();
        let pull = json!({"commits": {"nodes": [{"commit": {"oid": oid, "statusCheckRollup": {"contexts": {"nodes": nodes}}}}]}});
        let answer = json!({"data": {"n0": {"pullRequest": pull}}});
        std::fs::write(self.dir.join("names.json"), answer.to_string()).unwrap();
    }

    fn mark(&self, name: &str, on: bool) {
        let mark = self.dir.join(name);
        match on {
            true => std::fs::write(mark, "").unwrap(),
            false => std::fs::remove_file(mark).unwrap(),
        }
    }

    fn calls(&self) -> Vec<String> {
        let calls = std::fs::read_to_string(self.dir.join("calls")).unwrap_or_default();
        let asks = calls.lines().filter(|l| l.contains("graphql"));
        asks.map(str::to_string).collect()
    }
}

/// One of the user's that can be merged, as GitHub gives it.
fn pull(number: u64, head: &str, base: &str, title: &str) -> Value {
    json!({
        "number": number, "title": title, "isDraft": false, "updatedAt": "2027-01-01T10:00:00Z",
        "mergeable": "MERGEABLE", "mergeStateStatus": "CLEAN", "reviewDecision": null,
        "baseRefName": base, "headRefName": head, "headRefOid": format!("c{number}"),
        "isCrossRepository": false, "author": {"login": "sample-me"},
        "reviewRequests": {"totalCount": 0, "nodes": []},
        "commits": {"nodes": [{"commit": {"statusCheckRollup": checks(&[("SUCCESS", 3)])}}]},
    })
}

fn checks(counts: &[(&str, u32)]) -> Value {
    let counts: Vec<Value> = (counts.iter())
        .map(|(state, count)| json!({"state": state, "count": count}))
        .collect();
    json!({"state": "SUCCESS", "contexts": {"checkRunCountsByState": counts, "statusContextCountsByState": []}})
}

fn with_checks(mut pull: Value, counts: &[(&str, u32)]) -> Value {
    pull["commits"]["nodes"][0]["commit"]["statusCheckRollup"] = checks(counts);
    pull
}

/// A Trek whose project is a checkout of `acme/web`, and a phone with the page open.
fn trek(gh: &Gh, cx: &mut TestAppContext) -> Trek {
    let trek = open(cx);
    let origin = "git@github.com:acme/web.git";
    make_repo(&trek, cx);
    git(&trek, &["remote", "add", "origin", origin]);
    let path = gh.path();
    trek.update(cx, |ws, cx| {
        ws.reload(cx);
        ws.pr_checks.set_gh_path(Some(path));
        ws.start_test_remote();
        ws.pulls.open = true;
    });
    trek
}

fn git(trek: &Trek, args: &[&str]) {
    let out = std::process::Command::new("git")
        .arg("-C")
        .arg(&trek.project)
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success());
}

/// What a phone that opens the page, or pulls it down (`again`), is told at once.
fn ask(trek: &Trek, again: bool, cx: &mut TestAppContext) -> tr::PullRequests {
    let list = begin(trek, again, cx);
    cx.run_until_parked();
    list
}

/// `ask`, with the reading it starts still to come.
fn begin(trek: &Trek, again: bool, cx: &mut TestAppContext) -> tr::PullRequests {
    let (reply, mut got) = tokio::sync::oneshot::channel();
    let req = tr::PullRequestsRequest { again };
    trek.ws.update(cx, |ws, cx| {
        ws.remote_request(tr::HostRequest::PullRequests { req, reply }, cx)
    });
    got.try_recv().expect("answered at once").unwrap()
}

/// The list once nothing is being read any more.
async fn read(trek: &Trek, cx: &mut TestAppContext) -> tr::PullRequests {
    trek.wait(cx, "the pull requests are read", |ws| !ws.pulls.reading)
        .await;
    trek.read(cx, |ws, _| ws.pulls.told.clone())
}

/// `ms` later, the page's beat; and what's known once that's over.
async fn later(trek: &Trek, ms: i64, cx: &mut TestAppContext) -> tr::PullRequests {
    trek.update(cx, |ws, cx| {
        ws.pulls.readings_were(ms);
        ws.pulls_tick(cx);
    });
    read(trek, cx).await
}

fn states(list: &tr::PullRequests) -> Vec<(u64, PullState, &str)> {
    (list.pulls.iter())
        .map(|r| (r.number, r.state, r.section.as_str()))
        .collect()
}

fn problems(list: &tr::PullRequests) -> Vec<&str> {
    (list.status.problems.iter())
        .map(|p| p.why.as_str())
        .collect()
}

#[test]
fn a_phone_gets_the_list_at_once_and_then_as_github_tells_it() {
    run(async |cx| {
        let gh = Gh::new("list");
        let failing = with_checks(
            pull(3, "c", "main", "Keep\u{202e} drafts\nwhen \u{7}offline"),
            &[("SUCCESS", 2), ("FAILURE", 2)],
        );
        let merged = json!({"number": 1, "title": "One", "state": "MERGED", "closedAt": chrono_now(),
            "baseRefName": "main", "headRefName": "one", "headRefOid": "x", "isCrossRepository": false,
            "author": {"login": "sample-me"}});
        let old = json!({"number": 2, "title": "Two", "state": "CLOSED", "closedAt": "2020-01-01T00:00:00Z",
            "baseRefName": "main", "headRefName": "two", "headRefOid": "x", "isCrossRepository": false,
            "author": null});
        let open = [
            pull(5, "b", "a", "Sign out every device"),
            pull(4, "a", "main", "Refresh sessions"),
            failing,
        ];
        gh.says(&[(&open, &[merged, old])]);
        gh.names("c3", &["clippy", "Test (macOS)"]);
        let trek = trek(&gh, cx);

        let first = ask(&trek, false, cx);
        assert!(first.pulls.is_empty() && first.status.reading);
        assert_eq!(first.status.read_at, None);

        let list = read(&trek, cx).await;
        assert_eq!(
            states(&list),
            [
                (3, PullState::Failing, "needs_you"),
                (4, PullState::Ready, "needs_you"),
                (5, PullState::After, "needs_you"),
                (1, PullState::Merged, "closed"),
            ]
        );
        assert!(list.rev > first.rev && list.status.read_at.is_some());
        assert!(!list.status.reading && list.status.problems.is_empty());
        let (failing, base, after) = (&list.pulls[0], &list.pulls[1], &list.pulls[2]);
        // Other people's words, on one line and as they read.
        assert_eq!(failing.title, "Keep drafts when offline");
        assert_eq!(failing.failing, ["clippy", "Test (macOS)"]);
        assert_eq!((failing.passed, failing.failed), (2, 2));
        assert_eq!(base.key, "acme/web#4");
        assert_eq!(base.url, "https://github.com/acme/web/pull/4");
        assert_eq!(base.stack, Some(base.key.clone()));
        assert_eq!(
            (after.stack.clone(), after.after),
            (base.stack.clone(), Some(4))
        );
        assert!(base.needs_you && !after.needs_you);
        // The lists, and the names of what failed.
        assert_eq!(gh.calls().len(), 2);
    });
}

fn chrono_now() -> String {
    let ms = trek_core::store::now_ms();
    chrono::DateTime::from_timestamp_millis(ms)
        .unwrap()
        .to_rfc3339()
}

#[test]
fn github_is_asked_only_while_the_page_is_open_and_once_for_every_phone() {
    run(async |cx| {
        let gh = Gh::new("often");
        let running = with_checks(
            pull(4, "a", "main", "Refresh sessions"),
            &[("SUCCESS", 2), ("IN_PROGRESS", 3)],
        );
        gh.says(&[(&[running], &[])]);
        let trek = trek(&gh, cx);
        ask(&trek, false, cx);
        let list = read(&trek, cx).await;
        assert_eq!(states(&list), [(4, PullState::Running, "open")]);
        assert_eq!(list.pulls[0].left, 3);

        // A second phone, and one that pulls: the answer there is.
        assert_eq!(ask(&trek, false, cx), list);
        assert_eq!(ask(&trek, true, cx), list);
        read(&trek, cx).await;
        assert_eq!(gh.calls().len(), 1);

        // While checks run, every minute.
        let same = later(&trek, MINUTE - 5_000, cx).await;
        assert_eq!((gh.calls().len(), same.rev), (1, list.rev));
        gh.says(&[(&[pull(4, "a", "main", "Refresh sessions")], &[])]);
        let ready = later(&trek, 5_000, cx).await;
        assert_eq!(gh.calls().len(), 2);
        assert_eq!(states(&ready), [(4, PullState::Ready, "needs_you")]);

        // Every five minutes once none do, and sooner for someone who pulls.
        later(&trek, 4 * MINUTE, cx).await;
        assert_eq!(gh.calls().len(), 2);
        ask(&trek, true, cx);
        read(&trek, cx).await;
        assert_eq!(gh.calls().len(), 3);
        later(&trek, 5 * MINUTE, cx).await;
        assert_eq!(gh.calls().len(), 4);

        // The last phone closes the page.
        trek.update(cx, |ws, cx| {
            ws.pulls.open = false;
            ws.pulls.readings_were(60 * MINUTE);
            assert!(!ws.pulls_tick(cx));
        });
        read(&trek, cx).await;
        assert_eq!(gh.calls().len(), 4);
        // Opened again, it has what was there, and reads it anew.
        trek.update(cx, |ws, _| ws.pulls.open = true);
        let again = ask(&trek, false, cx);
        assert_eq!(states(&again), states(&ready));
        assert!(again.status.reading);
        read(&trek, cx).await;
        assert_eq!(gh.calls().len(), 5);
    });
}

#[test]
fn a_project_that_is_hidden_is_not_asked_about_and_its_rows_go() {
    run(async |cx| {
        let gh = Gh::new("hidden");
        gh.says(&[(&[pull(4, "a", "main", "Refresh sessions")], &[])]);
        let trek = trek(&gh, cx);
        ask(&trek, false, cx);
        assert_eq!(read(&trek, cx).await.pulls.len(), 1);
        let key = trek.project.display().to_string();
        trek.update(cx, |ws, cx| {
            ws.settings.hidden_projects.push(key);
            ws.pulls_tick(cx);
        });
        let list = later(&trek, 60 * MINUTE, cx).await;
        assert!(list.pulls.is_empty() && list.status.no_projects, "{list:?}");
        ask(&trek, true, cx);
        read(&trek, cx).await;
        assert_eq!(gh.calls().len(), 1);
    });
}

#[test]
fn a_project_somewhere_else_is_not_looked_for_on_github() {
    run(async |cx| {
        let gh = Gh::new("elsewhere");
        let trek = trek(&gh, cx);
        let url = "https://gitlab.com/acme/web.git";
        git(&trek, &["remote", "set-url", "origin", url]);
        ask(&trek, false, cx);
        let list = read(&trek, cx).await;
        assert!(list.status.no_projects && list.status.problems.is_empty());
        assert!(gh.calls().is_empty());
    });
}

#[test]
fn what_cannot_be_read_says_why_and_what_was_read_stays() {
    run(async |cx| {
        let gh = Gh::new("why");
        gh.mark("signed-out", true);
        let trek = trek(&gh, cx);
        ask(&trek, false, cx);
        assert_eq!(problems(&read(&trek, cx).await), ["signed_out"]);
        gh.mark("signed-out", false);

        gh.says(&[(&[pull(4, "a", "main", "Refresh sessions")], &[])]);
        let list = later(&trek, 5 * MINUTE, cx).await;
        assert!(problems(&list).is_empty() && list.pulls.len() == 1);

        // Offline: what was read stays, with when that was.
        gh.mark("offline", true);
        let away = later(&trek, 5 * MINUTE, cx).await;
        assert_eq!(problems(&away), ["offline"]);
        assert_eq!(away.pulls, list.pulls);
        assert_eq!(away.status.read_at, list.status.read_at);
        let asked = gh.calls().len();
        later(&trek, 5 * MINUTE, cx).await;
        assert_eq!(gh.calls().len(), asked, "nothing goes out while offline");
        // Pulled down, it's tried.
        gh.mark("offline", false);
        ask(&trek, true, cx);
        assert!(problems(&read(&trek, cx).await).is_empty());

        // There's no access to it any more: its rows aren't this login's to see.
        let none = json!([{"type": "NOT_FOUND", "path": ["r0"], "message": "gone"}]);
        gh.says_with(&[], 4_900, none);
        let gone = later(&trek, 5 * MINUTE, cx).await;
        assert_eq!(problems(&gone), ["no_access"]);
        assert_eq!(gone.status.problems[0].project_ids.len(), 1);
        assert!(gone.pulls.is_empty());
    });
}

/// As far as GitHub's `n`th answer: given, and not read yet.
fn until_asked(n: usize, gh: &Gh, cx: &mut TestAppContext) {
    while gh.calls().len() < n {
        assert!(cx.executor().tick(), "asked {} times", gh.calls().len());
    }
}

/// Another project beside the trek's own, a checkout of `origin`.
fn project(trek: &Trek, origin: &str, cx: &mut TestAppContext) -> PathBuf {
    let dir = common::new_project("other");
    for args in [&["init", "-q"][..], &["remote", "add", "origin", origin]] {
        let git = std::process::Command::new("git")
            .arg("-C")
            .arg(&dir)
            .args(args)
            .status();
        assert!(git.unwrap().success());
    }
    trek.update(cx, |ws, cx| ws.add_project(dir.clone(), cx));
    dir
}

#[test]
fn a_server_with_no_login_holds_up_nothing_but_itself() {
    run(async |cx| {
        let gh = Gh::new("two-hosts");
        gh.mark("signed-out-github.acme.example", true);
        gh.says(&[(&[], &[])]);
        let trek = trek(&gh, cx);
        project(&trek, "git@github.acme.example:acme/api.git", cx);
        ask(&trek, false, cx);
        let list = read(&trek, cx).await;
        assert_eq!(gh.calls().len(), 2);
        assert_eq!(problems(&list), ["signed_out"]);
        assert_eq!(list.status.problems[0].project_ids.len(), 1);
        assert!(list.status.read_at.is_some());
        // It's still said once the other was read again.
        let list = later(&trek, MINUTE, cx).await;
        assert_eq!(problems(&list), ["signed_out"]);
        // No login for either: there's nothing to show.
        gh.mark("signed-out-github.com", true);
        let list = later(&trek, 5 * MINUTE, cx).await;
        assert_eq!(problems(&list), ["signed_out"]);
        assert!(list.status.problems[0].project_ids.is_empty());
    });
}

#[test]
fn what_is_closed_or_hidden_during_a_reading_is_not_asked_about() {
    run(async |cx| {
        let gh = Gh::new("during");
        gh.says(&[(&[], &[]), (&[], &[]), (&[], &[]), (&[], &[])]);
        let trek = trek(&gh, cx);
        // Two questions' worth: `web`, `a` to `c`, and then `x`.
        let add = |name: &str, cx: &mut TestAppContext| {
            project(&trek, &format!("git@github.com:acme/{name}.git"), cx)
        };
        for name in ["a", "b", "c"] {
            add(name, cx);
        }
        let last = add("x", cx);
        begin(&trek, false, cx);
        until_asked(1, &gh, cx);
        let asked = gh.calls()[0].clone();
        // Whichever is left for the second question is hidden.
        let names = ["web", "a", "b", "c", "x"];
        let left = names
            .iter()
            .find(|n| !asked.contains(&format!("name:\"{n}\"")));
        assert_eq!(left, Some(&"x"), "{asked}");
        trek.update(cx, |ws, _| {
            ws.settings.hidden_projects.push(last.display().to_string());
        });
        read(&trek, cx).await;
        assert_eq!(gh.calls().len(), 1);

        // Shown again, and the page closed while the first question is out.
        trek.ws.update(cx, |ws, cx| {
            ws.settings.hidden_projects.clear();
            ws.pulls.readings_were(60 * MINUTE);
            ws.pulls_tick(cx);
        });
        until_asked(2, &gh, cx);
        trek.update(cx, |ws, _| ws.pulls.open = false);
        read(&trek, cx).await;
        assert_eq!(gh.calls().len(), 2);
    });
}

#[test]
fn until_every_project_was_read_nothing_says_there_are_none() {
    run(async |cx| {
        let gh = Gh::new("part");
        gh.says(&[(&[], &[]), (&[], &[]), (&[], &[]), (&[], &[])]);
        let trek = trek(&gh, cx);
        for name in ["a", "b", "c", "x"] {
            project(&trek, &format!("git@github.com:acme/{name}.git"), cx);
        }
        let first = begin(&trek, false, cx);
        assert!(first.status.read_at.is_none());
        // The first four are read, and have none.
        until_asked(2, &gh, cx);
        let part = trek.read(cx, |ws, _| ws.pulls.told.clone());
        assert!(part.status.read_at.is_none() && part.status.reading);
        let list = read(&trek, cx).await;
        assert!(list.status.read_at.is_some() && list.status.problems.is_empty());
        // One that's added has to be read before the whole is.
        project(&trek, "git@github.com:acme/y.git", cx);
        trek.update(cx, |ws, _| {
            while ws.pr_checks.take_first(trek_core::store::now_ms()) {}
        });
        let list = later(&trek, MINUTE, cx).await;
        assert_eq!(problems(&list), ["limited"]);
        assert_eq!(gh.calls().len(), 2);
    });
}

#[test]
fn once_the_routine_looks_are_used_up_the_list_stands_still_quietly() {
    run(async |cx| {
        let gh = Gh::new("routine");
        gh.says(&[(&[pull(4, "a", "main", "Refresh sessions")], &[])]);
        let trek = trek(&gh, cx);
        ask(&trek, false, cx);
        let list = read(&trek, cx).await;
        trek.update(cx, |ws, _| {
            while ws.pr_checks.take_poll(trek_core::store::now_ms()) {}
        });
        for _ in 0..3 {
            assert_eq!(later(&trek, 5 * MINUTE, cx).await, list);
        }
        assert_eq!(gh.calls().len(), 1);
        // Someone who pulls goes ahead of them.
        ask(&trek, true, cx);
        read(&trek, cx).await;
        assert_eq!(gh.calls().len(), 2);
    });
}

#[test]
fn a_repository_that_has_another_name_now_keeps_its_threads() {
    run(async |cx| {
        let gh = Gh::new("renamed");
        // By its old name and by its new one, it's the same.
        let open = [pull(4, "a", "main", "Refresh sessions")];
        gh.says(&[(&open, &[]), (&open, &[])]);
        let file = gh.dir.join("graphql.json");
        let text = std::fs::read_to_string(&file).unwrap();
        let named = text.replace(
            "\"defaultBranchRef\"",
            "\"nameWithOwner\":\"Acme/web-app\",\"defaultBranchRef\"",
        );
        std::fs::write(&file, named).unwrap();
        let trek = trek(&gh, cx);
        // Another checkout, whose origin has the new name.
        project(&trek, "https://github.com/Acme/web-app.git", cx);
        let id = trek.quiet_thread(cx);
        let dir = trek.project.clone();
        // Opened when it had its old name, which the thread's card still has.
        trek.update(cx, |ws, cx| {
            let url = "https://github.com/acme/web/pull/4";
            ws.pr_checks_track(&id, url, &dir, "Refresh sessions", cx);
        });
        ask(&trek, false, cx);
        read(&trek, cx).await;
        let list = later(&trek, 5 * MINUTE, cx).await;
        assert_eq!(list.pulls.len(), 1, "one repository");
        assert_eq!(list.pulls[0].key, "Acme/web-app#4");
        assert_eq!(list.pulls[0].url, "https://github.com/Acme/web-app/pull/4");
        assert_eq!(list.pulls[0].thread_id, Some(id));
    });
}

#[test]
fn a_merged_one_still_opens_its_thread_after_a_restart() {
    run(async |cx| {
        let gh = Gh::new("merged-thread");
        let merged = json!({"number": 1, "title": "One", "state": "MERGED", "closedAt": chrono_now(),
            "baseRefName": "main", "headRefName": "one", "headRefOid": "x", "isCrossRepository": false,
            "author": {"login": "sample-me"}});
        gh.says(&[(&[], &[merged])]);
        let trek = trek(&gh, cx);
        let id = trek.quiet_thread(cx);
        let dir = trek.project.clone();
        // Opened and merged while no device had the page open.
        trek.update(cx, |ws, cx| {
            let url = "https://github.com/acme/web/pull/1";
            ws.pr_checks_track(&id, url, &dir, "One", cx);
            let card = ws.pr_checks.watching(&id)[0].card.clone();
            let over = trek_app::pr_card::Card {
                phase: trek_app::pr_card::Phase::Merged,
                ..card
            };
            ws.pr_checks_saw(&id, "", &over, cx);
            assert!(ws.pr_checks.watching(&id).is_empty());
            ws.pulls_restarted();
        });
        ask(&trek, false, cx);
        let list = read(&trek, cx).await;
        assert_eq!(states(&list), [(1, PullState::Merged, "closed")]);
        assert_eq!(list.pulls[0].thread_id, Some(id));
    });
}

#[test]
fn what_is_known_only_in_part_is_said_and_nothing_is_ready_on_a_guess() {
    run(async |cx| {
        let gh = Gh::new("in-part");
        // This login may not read the checks: whether it's ready or failing isn't known.
        let mut unread = pull(4, "a", "main", "Refresh sessions");
        unread["commits"] = Value::Null;
        let refused = json!([{"type": "FORBIDDEN", "path": ["r0", "open", "nodes", 0, "commits"], "message": "no"}]);
        gh.says_with(&[(&[unread], &[])], 4_900, refused);
        let trek = trek(&gh, cx);
        ask(&trek, false, cx);
        let list = read(&trek, cx).await;
        assert_eq!(states(&list), [(4, PullState::Open, "open")]);
        assert_eq!(problems(&list), ["failed"]);
        assert_eq!(list.status.problems[0].project_ids.len(), 1);

        // Some failed, and GitHub doesn't say how many.
        let mut failing = pull(4, "a", "main", "Refresh sessions");
        failing["commits"]["nodes"][0]["commit"]["statusCheckRollup"] = json!({"state": "FAILURE",
            "contexts": {"checkRunCountsByState": null, "statusContextCountsByState": []}});
        gh.says(&[(&[failing], &[])]);
        let list = later(&trek, 5 * MINUTE, cx).await;
        assert_eq!(states(&list), [(4, PullState::Failing, "needs_you")]);
        assert_eq!((list.pulls[0].failed, problems(&list)), (0, vec!["failed"]));

        // All of it read: nothing is left to say.
        gh.says(&[(&[pull(4, "a", "main", "Refresh sessions")], &[])]);
        let list = later(&trek, 5 * MINUTE, cx).await;
        assert_eq!(states(&list), [(4, PullState::Ready, "needs_you")]);
        assert!(problems(&list).is_empty());
    });
}

#[test]
fn one_that_github_gives_as_nothing_stays_as_it_was_read() {
    run(async |cx| {
        let gh = Gh::new("lost");
        let one = || pull(4, "a", "main", "Refresh sessions");
        let two = || pull(5, "b", "main", "Sign out every device");
        let merged = json!({"number": 5, "title": "Sign out every device", "state": "MERGED",
            "closedAt": chrono_now(), "baseRefName": "main", "headRefName": "b", "headRefOid": "c5",
            "isCrossRepository": false, "author": {"login": "sample-me"}});
        gh.says(&[(&[one(), two()], &[])]);
        let trek = trek(&gh, cx);
        ask(&trek, false, cx);
        let whole = read(&trek, cx).await;
        assert_eq!(whole.pulls.len(), 2);

        let refused =
            || json!([{"path": ["r0", "open", "nodes", 1], "message": "Something went wrong"}]);
        gh.says_with(&[(&[one(), Value::Null], &[])], 4_900, refused());
        for _ in 0..2 {
            let list = later(&trek, 5 * MINUTE, cx).await;
            assert_eq!(states(&list), states(&whole));
            assert_eq!(problems(&list), ["failed"]);
            assert_eq!(list.status.left_out, 0);
            assert_eq!(
                list.status.read_at, whole.status.read_at,
                "as old as its oldest row"
            );
        }

        // Merged, or not among the open ones any more in an answer that has them all: it goes.
        gh.says_with(&[(&[one(), Value::Null], &[merged])], 4_900, refused());
        let list = later(&trek, 5 * MINUTE, cx).await;
        assert_eq!(
            states(&list),
            [
                (4, PullState::Ready, "needs_you"),
                (5, PullState::Merged, "closed")
            ]
        );
        gh.says(&[(&[one()], &[])]);
        let list = later(&trek, 5 * MINUTE, cx).await;
        assert_eq!(states(&list), [(4, PullState::Ready, "needs_you")]);
        assert!(problems(&list).is_empty() && list.status.read_at > whole.status.read_at);
    });
}

/// `pull`, while GitHub works out whether it can be merged.
fn working_out(mut pull: Value) -> Value {
    pull["mergeable"] = json!("UNKNOWN");
    pull["mergeStateStatus"] = json!("UNKNOWN");
    pull
}

#[test]
fn one_that_github_is_still_working_out_is_not_left_out_quietly() {
    run(async |cx| {
        let gh = Gh::new("unknown");
        let ready = || pull(4, "a", "main", "Refresh sessions");
        gh.says(&[(&[working_out(ready())], &[])]);
        let trek = trek(&gh, cx);
        ask(&trek, false, cx);
        let list = read(&trek, cx).await;
        assert_eq!(states(&list), [(4, PullState::Open, "open")]);
        // Nothing is wrong, and it isn't known yet that none needs the user.
        assert!(problems(&list).is_empty() && list.status.read_at.is_none());
        later(&trek, AGAIN_MS - 5_000, cx).await;
        assert_eq!(gh.calls().len(), 1);
        // Nor at a second look: it's said.
        let list = later(&trek, 5_000, cx).await;
        assert_eq!(gh.calls().len(), 2);
        assert_eq!(states(&list), [(4, PullState::Open, "open")]);
        assert_eq!(problems(&list), ["failed"]);
        assert!(list.status.read_at.is_some());
        // From then on once a minute, as long as it may still come.
        later(&trek, MINUTE - 5_000, cx).await;
        assert_eq!(gh.calls().len(), 2);
        gh.says(&[(&[ready()], &[])]);
        let list = later(&trek, 5_000, cx).await;
        assert_eq!(states(&list), [(4, PullState::Ready, "needs_you")]);
        assert!(problems(&list).is_empty());
    });
}

#[test]
fn a_merge_does_not_take_the_others_off_the_list_while_github_works_them_out() {
    run(async |cx| {
        let gh = Gh::new("after-a-merge");
        let one = || pull(4, "a", "main", "Refresh sessions");
        let two = || pull(5, "b", "main", "Sign out every device");
        gh.says(&[(&[one(), two()], &[])]);
        let trek = trek(&gh, cx);
        ask(&trek, false, cx);
        let before = read(&trek, cx).await;

        // Another was merged. One of these has a new commit since: of that nothing is known.
        let pushed = || {
            let mut two = two();
            two["headRefOid"] = json!("newer");
            two
        };
        gh.says(&[(&[working_out(one()), working_out(pushed())], &[])]);
        let list = later(&trek, 5 * MINUTE, cx).await;
        assert_eq!(
            states(&list),
            [
                (4, PullState::Ready, "needs_you"),
                (5, PullState::Open, "open")
            ]
        );
        assert!(problems(&list).is_empty());

        // It conflicts now, and GitHub takes longer over the other.
        let mut conflicts = one();
        conflicts["mergeable"] = json!("CONFLICTING");
        gh.says(&[(&[conflicts, working_out(pushed())], &[])]);
        let list = later(&trek, AGAIN_MS, cx).await;
        assert_eq!(gh.calls().len(), 3);
        assert_eq!(
            states(&list),
            [
                (4, PullState::Conflicts, "open"),
                (5, PullState::Open, "open")
            ]
        );
        assert_eq!(problems(&list), ["failed"]);

        gh.says(&[(&[one(), two()], &[])]);
        let list = later(&trek, MINUTE, cx).await;
        assert_eq!(states(&list), states(&before));
        assert!(problems(&list).is_empty());

        // Not known at the second look either, or nothing given for it: not ready on a guess.
        let refused =
            json!([{"path": ["r0", "open", "nodes", 0], "message": "Something went wrong"}]);
        for (second, errors) in [(working_out(one()), Value::Null), (Value::Null, refused)] {
            gh.says(&[(&[one(), two()], &[])]);
            later(&trek, 5 * MINUTE, cx).await;
            gh.says(&[(&[working_out(one()), two()], &[])]);
            let list = later(&trek, 5 * MINUTE, cx).await;
            assert_eq!((list.pulls.len(), list.pulls[0].number), (2, 4));
            assert_eq!(list.pulls[0].state, PullState::Ready);
            gh.says_with(&[(&[second, two()], &[])], 4_900, errors);
            let list = later(&trek, AGAIN_MS, cx).await;
            assert_eq!(
                states(&list),
                [
                    (5, PullState::Ready, "needs_you"),
                    (4, PullState::Open, "open")
                ]
            );
            assert_eq!(problems(&list), ["failed"]);
        }
    });
}

#[test]
fn what_was_known_stands_for_a_moment_and_no_longer() {
    run(async |cx| {
        let gh = Gh::new("no-second-look");
        let one = || pull(4, "a", "main", "Refresh sessions");
        gh.says(&[(&[one()], &[])]);
        let trek = trek(&gh, cx);
        ask(&trek, false, cx);
        read(&trek, cx).await;
        gh.says(&[(&[working_out(one())], &[])]);
        let list = later(&trek, 5 * MINUTE, cx).await;
        assert_eq!(states(&list), [(4, PullState::Ready, "needs_you")]);

        // The page was closed, and nobody looked: what the next opening is told at once.
        trek.update(cx, |ws, _| ws.pulls.readings_were(60 * MINUTE));
        let list = begin(&trek, false, cx);
        assert_eq!(states(&list), [(4, PullState::Open, "open")]);
        assert_eq!(problems(&list), ["failed"]);
        // That look is a first one again: GitHub may have begun anew.
        let list = read(&trek, cx).await;
        assert_eq!(states(&list), [(4, PullState::Ready, "needs_you")]);
        assert!(problems(&list).is_empty());

        // The second look had no answer: that's said, and nothing is ready on a guess.
        let none = json!([{"path": ["r0"], "message": "Something went wrong"}]);
        gh.says_with(&[], 4_900, none);
        let list = later(&trek, AGAIN_MS, cx).await;
        assert_eq!(states(&list), [(4, PullState::Open, "open")]);
        assert_eq!(problems(&list), ["failed"]);
        assert!(list.status.read_at.is_some());
    });
}

/// One of the user's with two failed checks.
fn failing() -> Value {
    with_checks(
        pull(3, "c", "main", "Keep drafts"),
        &[("SUCCESS", 2), ("FAILURE", 2)],
    )
}

#[test]
fn the_names_of_another_commit_s_checks_are_not_this_one_s() {
    run(async |cx| {
        let gh = Gh::new("pushed");
        gh.says(&[(&[failing()], &[])]);
        // Pushed between the two questions: the new commit's checks are fine.
        gh.names("newer", &[]);
        let trek = trek(&gh, cx);
        ask(&trek, false, cx);
        let list = read(&trek, cx).await;
        assert_eq!(gh.calls().len(), 2);
        assert_eq!(
            (list.pulls[0].state, list.pulls[0].failed),
            (PullState::Failing, 2)
        );
        assert!(list.pulls[0].failing.is_empty());
    });
}

#[test]
fn the_checks_of_a_project_hidden_during_the_reading_are_not_asked_about() {
    run(async |cx| {
        let gh = Gh::new("hidden-names");
        gh.says(&[(&[failing()], &[])]);
        gh.names("c3", &["clippy", "docs"]);
        let trek = trek(&gh, cx);
        begin(&trek, false, cx);
        until_asked(1, &gh, cx);
        let key = trek.project.display().to_string();
        trek.update(cx, |ws, _| ws.settings.hidden_projects.push(key));
        let list = read(&trek, cx).await;
        assert_eq!((gh.calls().len(), list.pulls.len()), (1, 0));
    });
}

#[test]
fn an_origin_that_changed_while_the_page_was_closed_is_looked_up() {
    run(async |cx| {
        let gh = Gh::new("origin");
        gh.says(&[(&[pull(4, "a", "main", "Refresh sessions")], &[])]);
        let trek = trek(&gh, cx);
        begin(&trek, false, cx);
        until_asked(1, &gh, cx);
        // Closed, and opened again before that reading is over.
        trek.update(cx, |ws, cx| {
            ws.pulls.open = false;
            assert!(!ws.pulls_tick(cx));
        });
        let other = "git@github.com:acme/other.git";
        git(&trek, &["remote", "set-url", "origin", other]);
        trek.update(cx, |ws, _| ws.pulls.open = true);
        begin(&trek, false, cx);
        read(&trek, cx).await;
        let list = later(&trek, 0, cx).await;
        assert_eq!(list.pulls[0].key, "acme/other#4");
    });
}

#[test]
fn a_wait_that_is_over_is_not_said_any_more() {
    run(async |cx| {
        let gh = Gh::new("wait-over");
        gh.says(&[(&[pull(4, "a", "main", "Refresh sessions")], &[])]);
        let trek = trek(&gh, cx);
        ask(&trek, false, cx);
        read(&trek, cx).await;
        let wait = |left: i64| {
            let until = trek_core::store::now_ms() + left;
            Some((trek_app::pr_card::GhFailure::RateLimited, Some(until)))
        };
        trek.update(cx, |ws, _| ws.pulls.failure = wait(MINUTE));
        assert_eq!(problems(&later(&trek, 0, cx).await), ["limited"]);
        // Over, and the project's own time hasn't come.
        trek.update(cx, |ws, _| ws.pulls.failure = wait(-1));
        assert!(problems(&later(&trek, 0, cx).await).is_empty());
        assert_eq!(gh.calls().len(), 1);
    });
}

#[test]
fn near_github_s_limit_nothing_more_is_asked() {
    run(async |cx| {
        let gh = Gh::new("limit");
        gh.says_with(
            &[(&[pull(4, "a", "main", "Refresh sessions")], &[])],
            900,
            Value::Null,
        );
        let trek = trek(&gh, cx);
        ask(&trek, false, cx);
        assert_eq!(read(&trek, cx).await.pulls.len(), 1);
        let list = later(&trek, 60 * MINUTE, cx).await;
        assert_eq!(problems(&list), ["limited"]);
        assert!(list.status.problems[0].until.is_some());
        ask(&trek, true, cx);
        read(&trek, cx).await;
        assert_eq!((gh.calls().len(), list.pulls.len()), (1, 1));
    });
}

#[test]
fn a_row_opens_the_thread_that_opened_it_and_is_the_user_s() {
    run(async |cx| {
        let gh = Gh::new("thread");
        // Opened by someone else's login: the thread here makes it the user's.
        let mut pull = pull(4, "a", "main", "Refresh sessions");
        pull["author"]["login"] = "sample-bot".into();
        gh.says(&[(&[pull], &[])]);
        let trek = trek(&gh, cx);
        ask(&trek, false, cx);
        let list = read(&trek, cx).await;
        assert_eq!(
            (list.pulls[0].needs_you, &list.pulls[0].thread_id),
            (false, &None)
        );

        let id = trek.quiet_thread(cx);
        let project = trek.project.clone();
        trek.update(cx, |ws, cx| {
            let url = "https://github.com/acme/web/pull/4";
            ws.pr_checks_track(&id, url, &project, "Refresh sessions", cx);
            ws.pulls_tick(cx);
        });
        let list = read(&trek, cx).await;
        assert_eq!(list.pulls[0].thread_id, Some(id));
        assert!(list.pulls[0].needs_you && list.pulls[0].section == "needs_you");
    });
}

#[test]
fn a_very_long_list_is_cut_and_says_how_much_is_left() {
    run(async |cx| {
        let gh = Gh::new("long");
        let long = "a very long title ".repeat(200);
        let open: Vec<Value> = (1..=50)
            .map(|n| pull(n, &format!("b{n}"), "main", &long))
            .collect();
        gh.says(&[(&open, &[])]);
        // GitHub has more than it gave.
        let file = gh.dir.join("graphql.json");
        let text = std::fs::read_to_string(&file).unwrap();
        let more = text.replace("\"totalCount\":50", "\"totalCount\":73");
        std::fs::write(&file, more).unwrap();
        let trek = trek(&gh, cx);
        ask(&trek, false, cx);
        let list = read(&trek, cx).await;
        assert_eq!((list.pulls.len(), list.status.left_out), (50, 23));
        assert!(list.pulls.iter().all(|r| r.title.chars().count() <= 201));
        // As many as may be listed, each as long as it may be: still a small message.
        let bytes = serde_json::to_vec(&list.pulls).unwrap().len() / list.pulls.len();
        assert!(bytes * (tr::MAX_OPEN_PULLS + tr::MAX_CLOSED_PULLS) < 512 * 1024);
    });
}
