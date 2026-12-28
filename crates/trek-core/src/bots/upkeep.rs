//! Upkeep jobs: New bot's roles that look after a code project (`super::Uses::Project`). The
//! owner picks one, the project and the day, and each run finds one small thing to put right in a
//! worktree of its own, never in the owner's checkout. It ends in one draft pull request at most,
//! or in a report where the project has no remote.
//!
//! The words are for any project in any language: what's particular to one is in its own
//! instructions file, which each job reads first. What a job must never do (merge, release,
//! comment) is said in its instructions and held by rules of the bot's own ([`access`]).

use super::access::Access;
use crate::HandHolding;
use crate::permission_rules::{PermissionRule, RuleAction, RuleKind};
use crate::worktree;
use std::path::{Path, PathBuf};
use trek_i18n::{Said, said};

/// What every job does before and after its own work.
macro_rules! job {
    ($own:literal) => {
        concat!(
            "First read the project's own instructions file (AGENTS.md, CLAUDE.md, CONTRIBUTING.md or its README) and follow it. Where it asks for more than this job allows, this job's limits win.\n\n",
            $own,
            "\n\nBefore you change anything:\n",
            "- You work in a git worktree on a branch made for this run. If the project has a remote, fetch it and start your branch from the newest commit of its default branch, so your pull request holds your change and nothing else.\n",
            "- Look for earlier work of this job that's still waiting: your open draft pull requests or, without a remote, the project's other branches. If one already makes this kind of change, don't start another: say which one is waiting and stop.\n",
            "\nHow to finish:\n",
            "- Make one small change that's easy to review. If there's nothing to put right, change nothing and say so.\n",
            "- Run the project's own tests and checks, and say what they said. Never say something passed that you didn't run.\n",
            "- Commit on your branch. If the project has a remote, push that branch with `git push -u origin HEAD` (any longer form is refused) and open one draft pull request that says what was wrong, what you changed and how you checked it.\n",
            "- Open it with the command line tool of the place the project is on, such as `gh` or `glab`, as it's signed in now. If that isn't there or isn't signed in, don't open one another way: not in a browser, and not with a token or sign-in you find. Say so, and give the name of your branch.\n",
            "- If the project has no remote, end with a report instead: what was wrong, what you changed, how you checked it, and the name of your branch.\n",
            "- Never merge, release, publish, tag or comment, never push to any other branch, and leave the pull request a draft."
        )
    };
}

pub const FLAKY_TESTS: &str = job!(
    "Find a test that sometimes fails and sometimes passes on the same code, and fix the cause.\n\
- Look for one by running the tests several times with nothing changed, and in the project's recent CI runs if you can read them. A test that fails every time isn't flaky: report it and leave it.\n\
- Find out why it changes its mind (timing, order, shared state, random values, the clock, the network) and fix that, in the test or in the code it tests. If the code under test is what's wrong, fix the code.\n\
- Never skip, delete or loosen a test, never retry it until it passes, and never hide the cause behind a longer wait.\n\
- Prove it: show it failing before your change, then run it many more times after it than it took to fail, and the whole suite once."
);

pub const DEAD_CODE: &str = job!(
    "Find code in the project that nothing uses, and remove it.\n\
- Prove each removal with a search of the whole project for its name: code, tests, scripts, build files, settings, templates and docs. Look also for uses that don't spell it out: a name put together from parts, reflection, a framework that finds things by their name or place.\n\
- Leave what other projects may use (a library's public interface), what only another system or build uses, and anything you aren't sure of. List those instead.\n\
- Only remove. Don't rename, tidy or rewrite what stays.\n\
- In the pull request or report, give for each removal what you searched for and that nothing else was found."
);

pub const DOCS: &str = job!(
    "Find statements in the project's docs that its code no longer matches, and correct them.\n\
- Compare the README, the docs and the comments that explain how to use the code with what the code does now: commands, options, defaults, names, paths and examples.\n\
- Correct only what you've checked, and give for each correction the file and line that shows it.\n\
- If the docs look right and the code looks wrong, change neither: report it.\n\
- Keep the docs' own style. Don't restructure them, reword what's true or add new pages."
);

/// Commands no job runs, whatever its level: what merges, releases or speaks for the owner on
/// GitHub and GitLab, and pushes to a branch that isn't its own. `api` can do all of that under
/// another name. What no list can name (a package registry, a main branch called something else)
/// is in the instructions alone.
const NEVER: [&str; 20] = [
    "gh pr merge",
    "gh pr ready",
    "gh pr comment",
    "gh pr review",
    "gh pr close",
    "gh issue comment",
    "gh issue close",
    "gh workflow run",
    "gh release",
    "gh api",
    "glab mr merge",
    "glab mr accept",
    "glab mr note",
    "glab release",
    "glab api",
    "git tag",
    "git push --tags",
    "git push main",
    "git push master",
    // `HEAD:main`, `+HEAD:refs/heads/release`.
    "git push *:*",
];

/// What a job starts with: it works on its own, as nobody is by when it runs, with no connections
/// and with [`NEVER`] denied. New bot shows the level before it's made, to change.
pub fn access() -> Access {
    Access {
        level: HandHolding::Auto,
        rules: NEVER
            .into_iter()
            .map(|c| PermissionRule::new(RuleKind::Command, c, RuleAction::Deny))
            .collect(),
        ..Access::safe()
    }
}

/// The top folder of the repository `dir` is in, if a job can work there: its worktree starts
/// from a branch with a commit on it. Else why not. A few quick local reads of git.
pub fn works_in(dir: &Path) -> Result<PathBuf, Said> {
    let root = worktree::checkout_root(dir);
    if !root.join(".git").exists() {
        return Err(said!(
            "bot-not-a-repository",
            folder = crate::paths::tildify(dir)
        ));
    }
    worktree::current_branch(&root).map_err(|e| Said::of(e.as_ref()))?;
    Ok(root)
}

#[cfg(test)]
mod tests {
    use super::super::{ROLES, Schedule, Uses, plain_roles};
    use super::*;
    use crate::permission_rules::{Call, decide};

    fn denied(line: &str) -> bool {
        decide(&access().rules, &Call::command("Bash", line), None)
            .is_some_and(|v| v.action == RuleAction::Deny)
    }

    #[test]
    fn every_job_is_weekly_and_works_in_a_project() {
        let jobs: Vec<_> = ROLES.iter().filter(|r| r.uses == Uses::Project).collect();
        assert_eq!(
            jobs.iter().map(|r| r.title()).collect::<Vec<_>>(),
            ["Fix flaky tests", "Remove dead code", "Update docs"]
        );
        for r in jobs {
            assert!(
                matches!(Schedule::parse(r.schedule), Ok(Schedule::Week { .. })),
                "{}",
                r.key
            );
            // Where there's no project to pick (the phone, Muse), it isn't offered.
            assert!(!plain_roles().any(|p| p.key == r.key), "{}", r.key);
        }
    }

    #[test]
    fn the_words_are_for_any_project() {
        for text in [FLAKY_TESTS, DEAD_CODE, DOCS] {
            assert!(text.starts_with("First read the project's own instructions file"));
            for said in [
                "this job's limits win",
                "one draft pull request",
                "no remote, end with a report",
                "Never merge, release, publish, tag or comment",
                "`git push -u origin HEAD`",
                "don't open one another way: not in a browser",
            ] {
                assert!(text.contains(said), "{said}: {text}");
            }
            let low = text.to_lowercase();
            for one in ["trek", "cargo", "npm", "pytest", "rust", "python"] {
                assert!(!low.contains(one), "{one}: {text}");
            }
        }
        assert!(FLAKY_TESTS.contains("Never skip, delete or loosen a test"));
        assert!(DEAD_CODE.contains("search of the whole project"));
    }

    #[test]
    fn a_job_cant_merge_release_or_comment() {
        for line in [
            "gh pr merge 12 --squash",
            "gh --repo a/b pr merge 12",
            "cd x && gh pr comment 3 --body hi",
            "gh pr ready 4",
            "gh pr close 3 --comment done",
            "gh issue close 3 -c done",
            "gh workflow run release.yml",
            "gh release create v1.0.0",
            "gh api -X PUT repos/a/b/pulls/1/merge",
            "glab mr merge 7",
            "glab mr accept 7",
            "git tag v1.0.0",
            "git push origin --tags",
            "git push origin main",
            "git push origin HEAD:main",
            "git push --force origin +HEAD:refs/heads/master",
        ] {
            assert!(denied(line), "{line}");
        }
        assert_eq!(access().level(), HandHolding::Auto);
        assert!(access().connections.is_empty());
    }

    #[test]
    fn a_job_can_do_its_work() {
        for line in [
            "git fetch origin && git reset --hard origin/main",
            "git push -u origin HEAD",
            "git push --set-upstream origin trek/find-one-flaky-test-and-fix",
            "git log main..HEAD --oneline",
            "git merge-base HEAD origin/main",
            "gh pr create --draft --title 'Fix a flaky test' --body-file body.md",
            "gh pr list --author @me --state open --draft",
            "gh run list --limit 20",
            "for i in $(seq 1 50); do python3 -m unittest -q || echo FAIL; done",
            "for i in 1 2 3; do npm test > /tmp/run-$i.log 2>&1; echo $?; done",
            "git commit -m \"$(cat <<'EOF'\nFix the order\nEOF\n)\"",
            "rg -n 'merge|release' src | head",
        ] {
            assert!(!denied(line), "{line}");
        }
    }

    #[test]
    fn a_job_works_where_a_worktree_can_start() {
        let dir = std::env::temp_dir().join(format!("trek-upkeep-{}", uuid::Uuid::new_v4()));
        let repo = dir.join("app");
        std::fs::create_dir_all(repo.join("src")).unwrap();
        let why = || works_in(&repo).unwrap_err();
        assert!(why().contains("isn't a git repository"), "{}", why());
        let git = |args: &[&str]| worktree::git(&repo, args).unwrap();
        git(&["init", "-q", "-b", "main"]);
        assert!(why().contains("no commits yet"), "{}", why());
        git(&["config", "user.email", "t@example.com"]);
        git(&["config", "user.name", "T"]);
        git(&["config", "commit.gpgsign", "false"]);
        git(&["commit", "-qm", "init", "--allow-empty"]);
        assert_eq!(works_in(&repo), Ok(repo.clone()));
        assert_eq!(works_in(&repo.join("src")), Ok(repo.clone()), "its top");
        git(&["checkout", "-q", "--detach"]);
        assert!(why().contains("detached HEAD"), "{}", why());
        let _ = std::fs::remove_dir_all(dir);
    }
}
