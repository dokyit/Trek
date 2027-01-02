//! `pulls-demo <state>`: four made-up projects on GitHub with pull requests, for the list a phone
//! paired with the isolated app shows. They come from a made-up `gh` in the disposable data
//! folder, which answers the questions `workspace::pulls` asks; nothing goes to GitHub. Each phone
//! with the page open gets what changed within seconds of the next call.
//!
//! States: `list` (every kind there is: a stack of three, failing and running checks, conflicts,
//! a draft, one somebody asked the user to review), `moved` (the stack's first is merged and the
//! rest moved up), `empty` (none open), `signed-out`, `limited`, `offline`.

use crate::pr_card::{self, now_ms};
use crate::workspace::Workspace;
use gpui_kit::*;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use trek_core::store::{Item, ToolStatus};
use trek_core::{AgentId, Effort, HandHolding, RunState};

/// Who the made-up `gh` is signed in as.
const ME: &str = "sample-me";

struct Demo {
    repo: &'static str,
    number: u64,
    title: &'static str,
    head: &'static str,
    base: &'static str,
    /// How many checks passed, are left, and the names of those that failed.
    checks: (u32, u32, &'static [&'static str]),
    minutes: i64,
    how: How,
    /// The thread it's from.
    thread: Option<&'static str>,
}

#[derive(Clone, Copy, PartialEq)]
enum How {
    Ready,
    Approved,
    Review,
    Waiting,
    Conflicts,
    Draft,
    Merged,
    Closed,
}

const fn demo(
    repo: &'static str,
    number: u64,
    title: &'static str,
    (head, base): (&'static str, &'static str),
    checks: (u32, u32, &'static [&'static str]),
    minutes: i64,
    how: How,
    thread: Option<&'static str>,
) -> Demo {
    Demo {
        repo,
        number,
        title,
        head,
        base,
        checks,
        minutes,
        how,
        thread,
    }
}

/// The thread, its project and its agent.
const THREADS: [(&str, &str, AgentId); 8] = [
    (
        "Ship the session refresh fix",
        "atlas-web",
        AgentId::ClaudeCode,
    ),
    (
        "A page for signed-in devices",
        "atlas-web",
        AgentId::ClaudeCode,
    ),
    ("New map tiles", "atlas-web", AgentId::Codex),
    ("Offline drafts", "fieldnotes", AgentId::Codex),
    ("Search inside pictures", "fieldnotes", AgentId::ClaudeCode),
    ("Forecast cache", "hut-api", AgentId::Codex),
    ("Moon phases", "tidepool", AgentId::ClaudeCode),
    (
        "Read the expiry from the token",
        "atlas-web",
        AgentId::ClaudeCode,
    ),
];

const PULLS: [Demo; 12] = [
    demo(
        "atlas-web",
        128,
        "Refresh sessions in the auth middleware",
        ("refresh", "main"),
        (14, 0, &[]),
        4,
        How::Approved,
        Some(THREADS[0].0),
    ),
    demo(
        "atlas-web",
        131,
        "Sign out every device at once",
        ("sign-out", "refresh"),
        (14, 0, &[]),
        4,
        How::Approved,
        Some(THREADS[0].0),
    ),
    demo(
        "atlas-web",
        134,
        "Show where you're signed in",
        ("devices", "sign-out"),
        (8, 6, &[]),
        1,
        How::Ready,
        Some(THREADS[1].0),
    ),
    demo(
        "fieldnotes",
        87,
        "Keep drafts when the connection drops",
        ("drafts", "main"),
        (9, 0, &["clippy", "Test (macOS)"]),
        12,
        How::Ready,
        Some(THREADS[3].0),
    ),
    demo(
        "tidepool",
        412,
        "Fix the tide chart on small screens",
        ("chart", "main"),
        (9, 0, &[]),
        120,
        How::Review,
        None,
    ),
    demo(
        "fieldnotes",
        90,
        "Search notes by what's in their pictures",
        ("search", "main"),
        (0, 3, &[]),
        2,
        How::Approved,
        Some(THREADS[4].0),
    ),
    demo(
        "hut-api",
        57,
        "Cache hut forecasts for an hour",
        ("cache", "main"),
        (11, 0, &[]),
        40,
        How::Conflicts,
        Some(THREADS[5].0),
    ),
    demo(
        "tidepool",
        409,
        "Moon phases under the tide chart",
        ("moon", "main"),
        (9, 0, &[]),
        180,
        How::Waiting,
        Some(THREADS[6].0),
    ),
    demo(
        "atlas-web",
        140,
        "Try the new map tiles",
        ("tiles", "main"),
        (14, 0, &[]),
        1_440,
        How::Draft,
        Some(THREADS[2].0),
    ),
    demo(
        "atlas-web",
        126,
        "Read session expiry from the token",
        ("expiry", "main"),
        (14, 0, &[]),
        60,
        How::Merged,
        Some(THREADS[7].0),
    ),
    demo(
        "hut-api",
        55,
        "Swap the queue library",
        ("queue", "main"),
        (3, 0, &[]),
        1_500,
        How::Closed,
        None,
    ),
    demo(
        "fieldnotes",
        84,
        "Faster first load of a long note",
        ("load", "main"),
        (9, 0, &[]),
        300,
        How::Merged,
        None,
    ),
];

impl Demo {
    fn url(&self) -> String {
        format!("https://github.com/acme/{}/pull/{}", self.repo, self.number)
    }

    /// As the demo's state has it: after `moved`, #128 is merged and the one on it goes into main.
    fn now(&self, moved: bool) -> (How, &'static str, (u32, u32, &'static [&'static str]), i64) {
        match self.number {
            128 if moved => (How::Merged, self.base, self.checks, 0),
            131 if moved => (self.how, "main", self.checks, 0),
            134 if moved => (self.how, self.base, (14, 0, &[]), 0),
            _ => (self.how, self.base, self.checks, self.minutes),
        }
    }

    fn oid(&self) -> String {
        format!("{:07x}", self.number * 7919)
    }

    /// The pull request as the list's question gets it, or as the card's (`checks`: each of them).
    fn answer(&self, moved: bool, checks: Option<Value>) -> Value {
        let (how, base, (passed, left, failing), minutes) = self.now(moved);
        let at = chrono::DateTime::from_timestamp_millis(now_ms() - minutes * 60_000)
            .unwrap_or_default()
            .to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
        let counts = [
            ("SUCCESS", passed),
            ("IN_PROGRESS", left),
            ("FAILURE", failing.len() as u32),
        ];
        let counts: Vec<Value> = (counts.iter())
            .filter(|(_, n)| *n > 0)
            .map(|(state, count)| json!({"state": state, "count": count}))
            .collect();
        let rollup = checks.unwrap_or_else(|| {
            json!({"state": "SUCCESS", "contexts": {"checkRunCountsByState": counts, "statusContextCountsByState": []}})
        });
        let mine = self.thread.is_some();
        let asked: Vec<Value> = match how {
            How::Review => vec![json!({"requestedReviewer": {"login": ME}})],
            How::Waiting => vec![json!({"requestedReviewer": {"login": "sample-dev"}})],
            _ => vec![],
        };
        json!({
            "number": self.number, "title": self.title, "url": self.url(),
            "isDraft": how == How::Draft, "updatedAt": at, "closedAt": at,
            "state": match how { How::Merged => "MERGED", How::Closed => "CLOSED", _ => "OPEN" },
            "mergeable": if how == How::Conflicts { "CONFLICTING" } else { "MERGEABLE" },
            "mergeStateStatus": match how {
                How::Conflicts => "DIRTY",
                _ if left > 0 || !failing.is_empty() => "UNSTABLE",
                _ => "CLEAN",
            },
            "reviewDecision": match how {
                How::Approved => json!("APPROVED"),
                How::Review | How::Waiting => json!("REVIEW_REQUIRED"),
                _ => Value::Null,
            },
            "baseRefName": base, "headRefName": self.head, "headRefOid": self.oid(),
            "isCrossRepository": false, "author": {"login": if mine { ME } else { "sample-dev" }},
            "reviewRequests": {"totalCount": asked.len(), "nodes": asked},
            "commits": {"nodes": [{"commit": {"statusCheckRollup": rollup}}]},
        })
    }

    fn each_check(&self, moved: bool) -> Vec<Value> {
        let (_, _, (passed, left, failing), _) = self.now(moved);
        let check = |name: String, status: &str, conclusion: &str| {
            json!({"__typename": "CheckRun", "name": name, "status": status, "conclusion": conclusion,
                "detailsUrl": format!("https://github.com/acme/{}/actions/runs/1/job/1", self.repo)})
        };
        (failing.iter())
            .map(|n| check(n.to_string(), "COMPLETED", "FAILURE"))
            .chain((0..left).map(|i| check(format!("test {}", i + 1), "IN_PROGRESS", "")))
            .chain((0..passed).map(|i| check(format!("check {}", i + 1), "COMPLETED", "SUCCESS")))
            .collect()
    }
}

/// What the made-up `gh` answers from, and the program itself.
fn github(dir: &Path, state: &str) -> anyhow::Result<PathBuf> {
    let moved = state == "moved";
    let mut repos: Vec<&str> = PULLS.iter().map(|p| p.repo).collect();
    repos.sort_unstable();
    repos.dedup();
    for repo in repos {
        let nodes = |open: bool| -> Vec<Value> {
            (PULLS.iter())
                .filter(|p| p.repo == repo)
                .filter(|p| !matches!(p.now(moved).0, How::Merged | How::Closed) == open)
                .filter(|_| !open || state != "empty")
                .map(|p| p.answer(moved, None))
                .collect()
        };
        let open = nodes(true);
        let answer = json!({"defaultBranchRef": {"name": "main"},
            "open": {"totalCount": open.len(), "nodes": open}, "closed": {"nodes": nodes(false)}});
        std::fs::write(dir.join(format!("{repo}.json")), answer.to_string())?;
    }
    for p in &PULLS {
        let checks = p.each_check(moved);
        let names = json!({"pullRequest": {"commits": {"nodes": [{"commit": {"oid": p.oid(), "statusCheckRollup": {"contexts": {"nodes": checks}}}}]}}});
        std::fs::write(
            dir.join(format!("checks-{}.json", p.number)),
            names.to_string(),
        )?;
        // What the card asks (`gh pr view`): each check, and no commits.
        let mut view = p.answer(moved, None);
        view["statusCheckRollup"] = p.each_check(moved).into();
        view["commits"] = json!([]);
        std::fs::write(
            dir.join(format!("view-{}.json", p.number)),
            view.to_string(),
        )?;
    }
    std::fs::write(dir.join("state"), state)?;
    let gh = dir.join("gh");
    let script = r#"#!/bin/sh
dir='DIR'
case "$(cat "$dir/state")" in
  offline) echo 'error connecting to api.github.com' >&2; exit 1 ;;
  signed-out) echo 'To get started with GitHub CLI, please run:  gh auth login' >&2; exit 4 ;;
  limited) echo '{"errors":[{"type":"RATE_LIMITED","message":"API rate limit exceeded"}]}'; exit 1 ;;
esac
rate='{"limit":5000,"remaining":4900,"resetAt":"2100-01-01T00:00:00Z"}'
case "$1 $2" in
  'api graphql')
    printf '{"data":{"rateLimit":%s,"viewer":{"login":"ME"}' "$rate"
    printf '%s' "$*" | grep -oE '[rn][0-9]+:repository\(owner:"acme",name:"[a-z-]+"\)(\{pullRequest\(number:[0-9]+)?' |
      while IFS= read -r of; do
        name=${of#*name:\"}; name=${name%%\"*}
        case "$of" in
          n*) file="checks-${of##*number:}" ;;
          *) file=$name ;;
        esac
        printf ',"%s":' "${of%%:*}"; cat "$dir/$file.json"
      done
    printf '}}' ;;
  'api rate_limit') echo '{"resources":{"graphql":{"limit":5000,"remaining":4900,"reset":9999999999},"core":{"limit":5000,"remaining":4900,"reset":9999999999}}}' ;;
  'pr view')
    for a in "$@"; do case "$a" in */pull/*) cat "$dir/view-${a##*/}.json" ;; esac; done ;;
esac
"#;
    let script = script
        .replace("DIR", &dir.to_string_lossy().replace('\'', r"'\''"))
        .replace("ME", ME);
    std::fs::write(&gh, script)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&gh, std::fs::Permissions::from_mode(0o755))?;
    }
    Ok(gh)
}

/// A checkout of each repository, and the threads with their pull requests' cards.
fn projects(ws: &Entity<Workspace>, dir: &Path, cx: &mut App) -> anyhow::Result<()> {
    use trek_core::worktree::git;
    let path = |repo: &str| dir.join("code").join(repo);
    for repo in ["atlas-web", "fieldnotes", "hut-api", "tidepool"] {
        let path = path(repo);
        std::fs::create_dir_all(&path)?;
        let origin = format!("git@github.com:acme/{repo}.git");
        for args in [
            &["init", "-q", "-b", "main"][..],
            &["config", "user.email", "demo@example.com"],
            &["config", "user.name", "Demo"],
            &["config", "commit.gpgsign", "false"],
            &["commit", "-q", "--allow-empty", "-m", "First"],
            &["remote", "add", "origin", &origin],
        ] {
            git(&path, args)?;
        }
        ws.update(cx, |ws, cx| ws.add_project(path, cx));
    }
    let store = ws.read(cx).store.clone();
    for (title, repo, agent) in THREADS {
        let t = store.create_thread(
            Some(&path(repo)),
            agent,
            None,
            Effort::High,
            HandHolding::Auto,
        )?;
        let mut items = vec![Item::User {
            text: title.into(),
            images: vec![],
            at: Some(now_ms() - 3_600_000),
            resume: None,
            aside: false,
        }];
        for p in PULLS.iter().filter(|p| p.thread == Some(title)) {
            let card = pr_card::Card {
                kind: pr_card::Kind::Pr,
                title: p.title.into(),
                url: Some(p.url()),
                number: Some(p.number),
                head: p.head.into(),
                base: p.base.into(),
                repo_dir: path(repo).display().to_string(),
                phase: pr_card::Phase::Open,
                opened: true,
                created_ms: now_ms() - 3_000_000,
                ..Default::default()
            };
            items.push(Item::Tool {
                id: pr_card::row_id(&p.url()),
                title: "Pull request".into(),
                detail: serde_json::to_string(&card)?,
                output: String::new(),
                status: ToolStatus::Done,
            });
            // (Kept as well: the isolated app may start again on the same data.)
            store.add_pr_link(&p.url(), &t.id, now_ms())?;
            ws.update(cx, |ws, _| ws.pulls.link(&p.url(), &t.id));
        }
        items.push(Item::Assistant {
            text: "The pull request is open.".into(),
        });
        items.push(Item::TurnEnd {
            at: now_ms() - 2_900_000,
            took_secs: 640,
        });
        store.save_transcript(
            &t.id,
            &mut trek_core::transcript::Transcript::unsaved(items),
        )?;
        store.update_thread(&t.id, |t| {
            t.title = title.into();
            t.run_state = RunState::Idle;
            t.last_seen_at = now_ms();
        })?;
    }
    Ok(())
}

pub fn run(ws: &Entity<Workspace>, arg: &str, cx: &mut App) -> anyhow::Result<()> {
    anyhow::ensure!(cfg!(unix), "pulls-demo: its made-up `gh` is a shell script");
    let state = arg.trim();
    let known = ["list", "moved", "empty", "signed-out", "limited", "offline"];
    anyhow::ensure!(known.contains(&state), "pulls-demo {state}? ({known:?})");
    let dir = trek_core::paths::data_dir().join("pulls-demo");
    let first = !dir.exists();
    std::fs::create_dir_all(&dir)?;
    let gh = github(&dir, state)?;
    if first {
        // Half made, it isn't taken for made the next time.
        projects(ws, &dir, cx).inspect_err(|_| drop(std::fs::remove_dir_all(&dir)))?;
    }
    ws.update(cx, |ws, cx| {
        ws.pr_checks.set_gh_path(Some(gh));
        ws.pr_checks.waits_no_more();
        ws.reload(cx);
        ws.pulls.read_again();
        cx.notify();
    });
    Ok(())
}
