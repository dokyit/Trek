//! What of a folder's work git doesn't take along by itself, so that nobody finds out later.

use super::{Work, listed, read_differs, repo};
use crate::checkpoint::{Repo, TempIndex};
use anyhow::{Context as _, Result};
use std::collections::{HashMap, HashSet};
use std::path::Path;

/// Commits looked through for files that hold keys.
const LOOKED: &str = "--max-count=1000";

/// Files git was told not to look at (`update-index --assume-unchanged`, `--skip-worktree`).
pub(super) fn marked(repo: &Repo) -> Result<HashSet<String>> {
    Ok(marks(repo)?.into_iter().map(|(path, _)| path).collect())
}

/// Those files, and whether each may be left out of the folder (`--skip-worktree`).
fn marks(repo: &Repo) -> Result<HashMap<String, bool>> {
    let out = repo.run_raw(None, &["ls-files", "-v", "-z"], None)?;
    Ok(out
        .split('\0')
        .filter_map(|l| l.split_once(' '))
        .filter(|(tag, _)| *tag == "S" || tag.bytes().all(|b| b.is_ascii_lowercase()))
        .map(|(tag, path)| (path.to_string(), tag.eq_ignore_ascii_case("s")))
        .collect())
}

/// Those of them that are changed.
pub(super) fn hidden(repo: &Repo) -> Result<Vec<String>> {
    let there = |p: &str| std::fs::symlink_metadata(repo.top.join(p)).is_ok();
    let marks = marks(repo)?;
    // Deleted is a change too, but not of one git leaves out of the folder.
    let marked: Vec<&str> = (marks.iter())
        .filter(|(path, left_out)| !**left_out || there(path))
        .map(|(path, _)| path.as_str())
        .collect();
    if marked.is_empty() {
        return Ok(vec![]);
    }
    let index = TempIndex::new();
    repo.copy_index(&index)?;
    for mark in ["--no-assume-unchanged", "--no-skip-worktree"] {
        repo.run(
            Some(&index),
            &["update-index", mark, "-z", "--stdin"],
            Some(&listed(marked.iter().copied())),
        )?;
    }
    let changed = unlike_the_files(repo, &index)?;
    Ok((marked.into_iter())
        .filter(|p| changed.contains(*p))
        .map(str::to_string)
        .collect())
}

/// What `index` has otherwise than the folder.
pub(super) fn unlike_the_files(repo: &Repo, index: &TempIndex) -> Result<HashSet<String>> {
    let _ = repo.run(Some(index), &["update-index", "-q", "--refresh"], None);
    let args = [
        "diff-files",
        "--name-only",
        "-z",
        "--ignore-submodules=dirty",
    ];
    let out = repo.run_raw(Some(index), &args, None)?;
    Ok((out.split('\0'))
        .filter(|p| !p.is_empty())
        .map(str::to_string)
        .collect())
}

/// Files whose staged version is neither the last commit's nor the folder's: only the index has it.
pub(super) fn only_staged(repo: &Repo) -> Result<Vec<String>> {
    let args = [
        "diff-index",
        "--cached",
        "--no-renames",
        "--raw",
        "-z",
        "HEAD",
    ];
    let out = repo.run_raw(None, &args, None)?;
    let staged: Vec<String> = (read_differs(&out).into_iter())
        .filter(|d| !d.gone())
        .map(|d| d.path)
        .collect();
    if staged.is_empty() {
        return Ok(vec![]);
    }
    let index = TempIndex::new();
    repo.copy_index(&index)?;
    let unlike = unlike_the_files(repo, &index)?;
    Ok(staged.into_iter().filter(|p| unlike.contains(p)).collect())
}

/// Repositories inside this one whose work wouldn't be there: `tree` holds only which commit each
/// is at. One that's a submodule, at a commit that is pushed and that the project's last commit
/// names, can be fetched there; any other can't, or nobody would know to.
pub(super) fn inside(repo: &Repo, tree: &str) -> Result<Vec<String>> {
    let of = |tree: &str| -> Result<HashMap<String, String>> {
        let out = repo.run_raw(None, &["ls-tree", "-r", "-z", tree], None)?;
        Ok((out.split('\0'))
            .filter_map(|l| l.strip_prefix("160000 commit ")?.split_once('\t'))
            .map(|(commit, path)| (path.to_string(), commit.to_string()))
            .collect())
    };
    let now = of(tree)?;
    if now.is_empty() {
        return Ok(vec![]);
    }
    let committed = of("HEAD")?;
    let blob = format!("{tree}:.gitmodules");
    let args = [
        "config",
        "-z",
        "--blob",
        &blob,
        "--get-regexp",
        r"^submodule\..*\.path$",
    ];
    let modules = repo.run_raw(None, &args, None).unwrap_or_default();
    let modules: HashSet<&str> = (modules.split('\0'))
        .filter_map(|l| l.split_once('\n'))
        .map(|(_, path)| path)
        .collect();
    Ok((now.into_iter())
        .filter(|(path, commit)| {
            committed.get(path) != Some(commit)
                || !modules.contains(path.as_str())
                || !is_pushed(&repo.top.join(path))
        })
        .map(|(path, _)| path)
        .collect())
}

/// Whether the repository in folder `at` has no commit of its own; one that isn't fetched hasn't.
fn is_pushed(at: &Path) -> bool {
    if std::fs::symlink_metadata(at.join(".git")).is_err() {
        return true;
    }
    let args = ["rev-list", "--max-count=1", "HEAD", "--not", "--remotes"];
    repo(at).is_some_and(|r| r.run(None, &args, None).is_ok_and(|out| out.is_empty()))
}

/// How many commits no remote has, and the files in them that are there to hold keys. A
/// repository without a remote can't say.
pub(super) fn unpushed(repo: &Repo) -> Result<(usize, Vec<String>)> {
    let args = ["for-each-ref", "--count=1", "refs/remotes"];
    if repo.run(None, &args, None)?.is_empty() {
        return Ok((0, vec![]));
    }
    let args = ["rev-list", "--count", "HEAD", "--not", "--remotes"];
    let count = repo.run(None, &args, None)?.parse().unwrap_or(0);
    if count == 0 {
        return Ok((0, vec![]));
    }
    let out = repo.run_raw(
        None,
        &[
            "log",
            // What a merge has that neither side did, too.
            "-c",
            LOOKED,
            "--format=",
            "--name-only",
            "--no-renames",
            "--diff-filter=AM",
            "-z",
            "HEAD",
            "--not",
            "--remotes",
        ],
        None,
    )?;
    let mut keys: Vec<String> = (out.split('\0'))
        .map(|p| p.trim_start_matches('\n'))
        .filter(|p| !p.is_empty() && crate::bots::muse_control::is_secret_file(p))
        .map(str::to_string)
        .collect();
    keys.sort();
    keys.dedup();
    Ok((count, keys))
}

/// Branches and stashes made in a repository beside a thread's own branch.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Made {
    pub branches: Vec<String>,
    pub stashes: usize,
}

fn stashes(repo: &Repo) -> Vec<String> {
    let args = ["rev-list", "--walk-reflogs", "refs/stash", "--"];
    let out = repo.run(None, &args, None).unwrap_or_default();
    out.lines().map(str::to_string).collect()
}

/// The branches and stashes the repository at `dir` has, for [`made_since`]: one on a line.
pub fn refs_now(dir: &Path) -> Result<String> {
    let repo = repo(dir).context("not a git repository")?;
    let args = [
        "for-each-ref",
        "--format=%(objectname) %(refname)",
        "refs/heads",
    ];
    let mut out = repo.run(None, &args, None)?;
    for s in stashes(&repo) {
        out.push_str(&format!("\n{s} stash"));
    }
    Ok(out)
}

/// The branches with commits neither `work` nor a remote has, and the stashes, that came to the
/// repository at `dir` since `before` ([`refs_now`]). Not the branches other worktrees are on:
/// those are other threads', or the user's.
pub fn made_since(dir: &Path, before: &str, work: &Work) -> Result<Made> {
    let repo = repo(dir).context("not a git repository")?;
    let before: HashSet<&str> = before.lines().filter(|l| !l.is_empty()).collect();
    let stashes = (stashes(&repo).iter())
        .filter(|s| !before.contains(format!("{s} stash").as_str()))
        .count();
    let args = [
        "for-each-ref",
        "--format=%(objectname) %(refname) %(worktreepath)",
        "refs/heads",
    ];
    let now = repo.run(None, &args, None)?;
    let had = repo.run(
        None,
        &["for-each-ref", "--format=^%(objectname)", "refs/remotes"],
        None,
    )?;
    let mut known = format!("^{}\n{had}\n", work.files);
    for l in before.iter().filter(|l| !l.ends_with(" stash")) {
        if let Some((commit, _)) = l.split_once(' ') {
            known.push_str(&format!("^{commit}\n"));
        }
    }
    let mut branches = vec![];
    for line in now.lines() {
        let mut parts = line.splitn(3, ' ');
        let (Some(commit), Some(name)) = (parts.next(), parts.next()) else {
            continue;
        };
        let elsewhere = parts.next().is_some_and(|w| !w.is_empty());
        if elsewhere || before.contains(format!("{commit} {name}").as_str()) {
            continue;
        }
        let input = format!("{commit}\n{known}");
        let args = ["rev-list", "--ignore-missing", "--max-count=1", "--stdin"];
        let own = repo.run(None, &args, Some(input.as_bytes()))?;
        if !own.is_empty() {
            branches.push(name.trim_start_matches("refs/heads/").to_string());
        }
    }
    Ok(Made { branches, stashes })
}
