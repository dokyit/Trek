//! Threads in worktrees of their own. A thread can run in a separate checkout of its project on a
//! `trek/<slug>` branch, so two threads in one project never edit the same files. This module
//! makes those checkouts and takes the work back: what changed against the base branch, reverting
//! a file, committing, pushing, a pull request, merging into the base, and removing the checkout.
//!
//! Everything here runs `git` (or `gh`) and blocks: call it off the UI thread ([`plan`], a few
//! quick local reads, is the exception: a thread's worktree is picked as it's created).

use anyhow::{Context as _, Result, anyhow, bail};
use std::collections::HashSet;
use std::path::{Component, Path, PathBuf};
use trek_i18n::{Said, said};

/// Where a thread's checkout lives and what it's built on. Stored on the thread.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Worktree {
    /// The checkout, under [`worktrees_dir`].
    pub path: PathBuf,
    /// `trek/<slug>`.
    pub branch: String,
    /// The branch it started from, which it merges back into.
    pub base: String,
}

impl Worktree {
    /// The folder is gone (deleted by hand, or the disk it was on isn't there).
    pub fn is_missing(&self) -> bool {
        !self.path.join(".git").exists()
    }
}

pub const BRANCH_PREFIX: &str = "trek/";

/// Ignored files new worktrees get a copy of unless the project says otherwise: a fresh checkout
/// has none of them, and without them most apps don't start.
pub fn default_copy() -> Vec<String> {
    vec![".env".into(), ".env.local".into()]
}

/// Trek's worktrees: `<data dir>/worktrees/<repo>/<slug>`.
pub fn worktrees_dir() -> PathBuf {
    crate::paths::data_dir().join("worktrees")
}

/// Run git in `cwd`; its output, or what it said went wrong.
pub fn git(cwd: &Path, args: &[&str]) -> Result<String> {
    let out = crate::procs::command("git")
        .args(args)
        .current_dir(cwd)
        .env("PATH", crate::detect::login_path())
        // Never wait on a prompt nobody can see (credentials, an editor).
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_EDITOR", "true")
        .output()
        .map_err(crate::git::run_error)?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        let err = String::from_utf8_lossy(&out.stderr);
        let err = err.trim();
        Err(anyhow!(
            "{}",
            if err.is_empty() {
                format!("git {} failed", args.first().unwrap_or(&""))
            } else {
                err.to_string()
            }
        ))
    }
}

fn ok(cwd: &Path, args: &[&str]) -> bool {
    git(cwd, args).is_ok()
}

fn count(cwd: &Path, args: &[&str]) -> usize {
    git(cwd, args)
        .ok()
        .and_then(|s| s.trim().parse().ok())
        .unwrap_or(0)
}

/// A branch-name slug from the thread's first message: its first few words, lowercase ASCII.
pub fn slug(text: &str) -> String {
    const MAX: usize = 32;
    let mut out = String::new();
    for word in text
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .take(6)
    {
        let word = word.to_ascii_lowercase();
        let room = MAX.saturating_sub(out.len() + usize::from(!out.is_empty()));
        if room < word.len().min(4) {
            break;
        }
        if !out.is_empty() {
            out.push('-');
        }
        out.push_str(&word[..word.len().min(room)]);
    }
    if out.is_empty() { "thread".into() } else { out }
}

/// The branch HEAD is on in `repo`, or why a worktree can't start from it.
pub fn current_branch(repo: &Path) -> Result<String> {
    git(repo, &["rev-parse", "--verify", "--quiet", "HEAD"]).map_err(no_head)?;
    match git(repo, &["symbolic-ref", "--short", "-q", "HEAD"]) {
        Ok(b) if !b.trim().is_empty() => Ok(b.trim().to_string()),
        _ => bail!(
            "The project folder isn't on a branch (detached HEAD). Switch to a branch to start a thread in a worktree."
        ),
    }
}

/// Why there's no HEAD to start a worktree from, given what `git rev-parse HEAD` said. No git at
/// all isn't a repository without commits: that says how to get git.
fn no_head(e: anyhow::Error) -> anyhow::Error {
    if e.is::<crate::git::GitMissing>() {
        e
    } else {
        anyhow!(
            "The repository has no commits yet. Commit something first, then start a thread in a worktree."
        )
    }
}

fn branch_exists(repo: &Path, branch: &str) -> bool {
    ok(
        repo,
        &[
            "show-ref",
            "--verify",
            "--quiet",
            &format!("refs/heads/{branch}"),
        ],
    )
}

/// Pick the branch and folder for a new thread's worktree in `repo`: `trek/<slug>` off the
/// branch the project folder is on, at `<worktrees>/<repo>/<slug>` (Trek passes
/// [`worktrees_dir`]). Nothing is made yet ([`add`] does that), so worktrees already picked for
/// other threads are passed as `taken`: one still being made has no folder or branch yet.
pub fn plan(worktrees: &Path, repo: &Path, hint: &str, taken: &[Worktree]) -> Result<Worktree> {
    let base = current_branch(repo)?;
    let name = repo
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "repo".into());
    let root = worktrees.join(name);
    let stem = slug(hint);
    let mut n = 1;
    loop {
        let s = if n == 1 {
            stem.clone()
        } else {
            format!("{stem}-{n}")
        };
        let (path, branch) = (root.join(&s), format!("{BRANCH_PREFIX}{s}"));
        let reserved = taken.iter().any(|w| w.path == path || w.branch == branch);
        if !reserved && !path.exists() && !branch_exists(repo, &branch) {
            return Ok(Worktree { path, branch, base });
        }
        n += 1;
    }
}

/// Check `wt` out: its branch if that exists (a worktree whose folder vanished), else a new one
/// off its base. Then copy `copy` (ignored files such as `.env`) in from the project folder.
/// Returns those left out that the user is told about ([`Copied::left_out`]).
pub fn add(repo: &Path, wt: &Worktree, copy: &[String]) -> Result<Vec<String>> {
    // Forget a checkout git still lists for a folder that's gone.
    let _ = git(repo, &["worktree", "prune"]);
    if let Some(parent) = wt.path.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("couldn't create {}", parent.display()))?;
    }
    let path = wt.path.to_string_lossy();
    let workers = checkout_workers(repo);
    let mut args = workers.as_deref().map_or(vec![], |w| vec!["-c", w]);
    args.extend(["worktree", "add"]);
    if branch_exists(repo, &wt.branch) {
        args.extend([&*path, &wt.branch]);
    } else {
        args.extend(["-b", &wt.branch, &path, &wt.base]);
    }
    git(repo, &args)?;
    Ok(copy_files(repo, &wt.path, copy).left_out)
}

/// The setting git writes a new worktree's files with, which the message waits for: one process a
/// core, eight at most. Left to itself git writes them one after another (and still does when
/// there are fewer than a hundred). None when the user has set it themselves.
fn checkout_workers(repo: &Path) -> Option<String> {
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get().min(8));
    let theirs = ok(repo, &["config", "--get", "checkout.workers"]);
    (!theirs).then(|| format!("checkout.workers={cores}"))
}

/// [`plan`] and [`add`] in one go.
pub fn create(worktrees: &Path, repo: &Path, hint: &str, copy: &[String]) -> Result<Worktree> {
    let wt = plan(worktrees, repo, hint, &[])?;
    add(repo, &wt, copy)?;
    Ok(wt)
}

/// What [`copy_files`] did, by paths relative to the project.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Copied {
    /// The entries copied.
    pub files: Vec<String>,
    /// What's there and was left out, which people are told: an entry that leads out of the project
    /// (by a link, as to an `.env` they share, or by its path, `../.env`), and in a folder that was
    /// copied, a link out of the project or to another folder.
    pub left_out: Vec<String>,
}

/// Copy each of `entries` (paths relative to the project: files or folders) that the project has,
/// git ignores, and the worktree doesn't. Only ignored ones: anything else would show up in the
/// worktree as the thread's own new file, and "Commit all" would commit it (a `.env` with secrets
/// the project never tracked).
///
/// A link is copied as the file it leads to when that's in the project too (`apps/web/.env` to the
/// project's own `.env`). One that leads out of it is left: what it names isn't the project's.
pub fn copy_files(repo: &Path, dest: &Path, entries: &[String]) -> Copied {
    let mut copied = Copied::default();
    let ignored = |path: &Path| {
        let path = path.to_string_lossy();
        ok(repo, &["check-ignore", "-q", "--", &path])
    };
    let Ok(home) = repo.canonicalize() else {
        return copied;
    };
    for entry in entries.iter().map(|e| e.trim()).filter(|e| !e.is_empty()) {
        // Inside the project only.
        let Some(rel) = in_project(repo, Path::new(entry)) else {
            if repo.join(entry).exists() {
                copied.left_out.push(entry.to_string());
            }
            continue;
        };
        let rel = rel.as_path();
        let dst = dest.join(rel);
        if dst.exists() {
            continue;
        }
        let Some(src) = inside(&home, &repo.join(rel)) else {
            // Git looks no further than a link, so it's asked about the folders on the way too.
            let mut way = rel.ancestors().filter(|a| !a.as_os_str().is_empty());
            if leads_out(&home, &repo.join(rel)) && way.any(ignored) {
                copied.left_out.push(entry.to_string());
            }
            continue;
        };
        if !ignored(rel) {
            continue;
        }
        // A folder on the way that's a link leads out of the worktree.
        if through_a_link(dest, rel) {
            continue;
        }
        let done = if src.is_dir() {
            walkdir::WalkDir::new(&src).into_iter().flatten().all(|e| {
                let within = e.path().strip_prefix(&src).unwrap_or(e.path());
                let to = dst.join(within);
                if e.file_type().is_dir() {
                    return std::fs::create_dir_all(&to).is_ok();
                }
                match inside(&home, e.path()) {
                    Some(from) if from.is_file() => std::fs::copy(from, &to).is_ok(),
                    // A link out of the project, to nothing or to a folder, or no file at all
                    // (a socket): the rest of the folder is still wanted.
                    there => {
                        if there.is_some_and(|p| p.is_dir()) || leads_out(&home, e.path()) {
                            let left = rel.join(within).to_string_lossy().into_owned();
                            // (Elsewhere a backslash is part of a name.)
                            copied.left_out.push(match cfg!(windows) {
                                true => left.replace('\\', "/"),
                                false => left,
                            });
                        }
                        true
                    }
                }
            })
        } else {
            src.is_file()
                && dst
                    .parent()
                    .is_none_or(|p| std::fs::create_dir_all(p).is_ok())
                && std::fs::copy(&src, &dst).is_ok()
        };
        if done {
            copied.files.push(entry.to_string());
        }
    }
    // Each once, and not a linked folder that's on the list itself and so was copied.
    // (However the list spells it: `.env`, `./.env`.)
    let key = |f: &String| {
        in_project(repo, Path::new(f)).unwrap_or_else(|| {
            let parts = Path::new(f).components();
            parts.filter(|c| *c != Component::CurDir).collect()
        })
    };
    let mut seen: HashSet<PathBuf> = copied.files.iter().map(key).collect();
    copied.left_out.retain(|f| seen.insert(key(f)));
    copied
}

/// `entry` as a path from `repo`, with no `.` or `..` in it, if by its words alone it's in there
/// and they name the same file: after a link, `..` is the folder above where it leads.
fn in_project(repo: &Path, entry: &Path) -> Option<PathBuf> {
    let mut rel = PathBuf::new();
    for part in entry.strip_prefix(repo).unwrap_or(entry).components() {
        match part {
            Component::Normal(name) => rel.push(name),
            Component::CurDir => {}
            Component::ParentDir if rel.pop() => {}
            _ => return None,
        }
    }
    let real = |path: &Path| repo.join(path).canonicalize().ok();
    let up = entry.components().any(|c| c == Component::ParentDir);
    (!up || real(entry) == real(&rel)).then_some(rel)
}

/// Where `path` really is, every link on the way and at its end followed (Windows' junctions too),
/// when that's in `home`, a project's folder as `canonicalize` gives it.
fn inside(home: &Path, path: &Path) -> Option<PathBuf> {
    path.canonicalize().ok().filter(|p| p.starts_with(home))
}

/// Whether `path` is there, but not in `home` (as [`inside`] has them).
fn leads_out(home: &Path, path: &Path) -> bool {
    path.canonicalize().is_ok_and(|p| !p.starts_with(home))
}

/// Whether one of the folders on the way to `rel` in `dest` is a symbolic link.
fn through_a_link(dest: &Path, rel: &Path) -> bool {
    let mut at = dest.to_path_buf();
    rel.components().any(|part| {
        at.push(part);
        std::fs::symlink_metadata(&at).is_ok_and(|m| m.file_type().is_symlink())
    })
}

/// A file the thread changed, against its base.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    pub path: String,
    /// `A`dded, `M`odified, `D`eleted, or `U`ntracked (new, not added to git yet).
    pub status: char,
    pub additions: i64,
    pub deletions: i64,
}

/// Everything a worktree thread changed: its commits plus what isn't committed yet.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Review {
    /// Where the branch left its base; changes are counted from here.
    pub merge_base: String,
    pub files: Vec<Change>,
    /// Commits on the branch that its base doesn't have.
    pub ahead: usize,
    /// Commits on the base since the branch left it.
    pub behind: usize,
    /// Files with changes not committed yet (untracked ones included).
    pub uncommitted: usize,
    /// Commits not pushed yet, when the branch has an upstream.
    pub unpushed: Option<usize>,
}

impl Review {
    pub fn additions(&self) -> i64 {
        self.files.iter().map(|f| f.additions).sum()
    }

    pub fn deletions(&self) -> i64 {
        self.files.iter().map(|f| f.deletions).sum()
    }
}

/// Split NUL-separated git output.
fn fields(s: &str) -> impl Iterator<Item = &str> {
    s.split('\0').filter(|f| !f.is_empty())
}

/// The largest untracked file that's read to count or show its lines: the list is read again
/// whenever the files change, and an agent's log or a dataset left in the folder can run to
/// gigabytes.
pub const UNTRACKED_READ: u64 = 4 << 20;

/// An untracked file's text, or why it isn't shown (the words a diff pane puts in its place).
pub fn read_untracked(path: &Path) -> std::result::Result<String, Said> {
    let size = std::fs::metadata(path)
        .map_err(|_| said!("git-file-unreadable"))?
        .len();
    if size > UNTRACKED_READ {
        return Err(said!("git-file-too-large"));
    }
    let bytes = std::fs::read(path).map_err(|_| said!("git-file-unreadable"))?;
    String::from_utf8(bytes).map_err(|_| said!("git-file-binary"))
}

fn line_count(path: &Path) -> i64 {
    read_untracked(path)
        .map(|s| s.lines().count() as i64)
        .unwrap_or(0)
}

/// What the worktree changed against its base: committed, staged, unstaged and untracked.
pub fn review(wt: &Worktree) -> Result<Review> {
    let dir = &wt.path;
    let merge_base = git(dir, &["merge-base", &wt.base, "HEAD"])
        .map_err(|_| anyhow!(said!("git-base-gone", base = &wt.base)))?
        .trim()
        .to_string();
    let mut stats = std::collections::HashMap::new();
    let numstat = git(
        dir,
        &["diff", "--no-renames", "--numstat", "-z", &merge_base],
    )?;
    for f in fields(&numstat) {
        let mut parts = f.splitn(3, '\t');
        if let (Some(a), Some(d), Some(p)) = (parts.next(), parts.next(), parts.next()) {
            stats.insert(
                p.to_string(),
                (a.parse().unwrap_or(0), d.parse().unwrap_or(0)),
            );
        }
    }
    let mut files = vec![];
    let names = git(
        dir,
        &["diff", "--no-renames", "--name-status", "-z", &merge_base],
    )?;
    let mut it = fields(&names);
    while let (Some(status), Some(path)) = (it.next(), it.next()) {
        let (additions, deletions) = stats.get(path).copied().unwrap_or((0, 0));
        files.push(Change {
            path: path.to_string(),
            status: status.chars().next().unwrap_or('M'),
            additions,
            deletions,
        });
    }
    for path in fields(&git(
        dir,
        &["ls-files", "--others", "--exclude-standard", "-z"],
    )?) {
        files.push(Change {
            path: path.to_string(),
            status: 'U',
            additions: line_count(&dir.join(path)),
            deletions: 0,
        });
    }
    files.sort_by(|a, b| a.path.cmp(&b.path));
    let uncommitted = git(dir, &["status", "--porcelain", "-uall"])
        .map(|s| s.lines().count())
        .unwrap_or(0);
    Ok(Review {
        ahead: count(
            dir,
            &["rev-list", "--count", &format!("{merge_base}..HEAD")],
        ),
        behind: count(dir, &["rev-list", "--count", &format!("HEAD..{}", wt.base)]),
        unpushed: git(dir, &["rev-list", "--count", "@{u}..HEAD"])
            .ok()
            .and_then(|s| s.trim().parse().ok()),
        merge_base,
        files,
        uncommitted,
    })
}

/// The diff of one changed file against the merge base (an untracked file, all added), or a word on
/// why there's none to show.
pub fn file_diff(wt: &Worktree, merge_base: &str, change: &Change) -> Said {
    if change.status == 'U' {
        return match read_untracked(&wt.path.join(&change.path)) {
            Ok(s) => s
                .lines()
                .map(|l| format!("+{l}"))
                .collect::<Vec<_>>()
                .join("\n")
                .into(),
            Err(why) => why,
        };
    }
    let diff = git(
        &wt.path,
        &["diff", "--no-renames", merge_base, "--", &change.path],
    )
    .unwrap_or_default();
    // A tracked binary is git's one line about it: said as the other paths say it.
    if diff.lines().any(|l| l.starts_with("Binary files ")) {
        return said!("git-file-binary");
    }
    diff.into()
}

/// Put one file back as it was at the merge base: changes and commits to it are undone in the
/// working tree (and index), and a file the thread added goes.
pub fn revert_file(wt: &Worktree, merge_base: &str, change: &Change) -> Result<()> {
    if change.status == 'U' {
        return std::fs::remove_file(wt.path.join(&change.path))
            .with_context(|| format!("couldn't delete {}", change.path));
    }
    let source = format!("--source={merge_base}");
    if change.status == 'A'
        && !ok(
            &wt.path,
            &["ls-files", "--error-unmatch", "--", &change.path],
        )
    {
        // Added in a commit but deleted since: nothing on disk or in the index to put back.
        return Ok(());
    }
    git(
        &wt.path,
        &[
            "restore",
            &source,
            "--staged",
            "--worktree",
            "--",
            &change.path,
        ],
    )
    .map(|_| ())
}

/// Commit everything in the worktree.
pub fn commit(dir: &Path, message: &str) -> Result<()> {
    if message.trim().is_empty() {
        bail!(said!("git-message-needed"));
    }
    git(dir, &["add", "-A"])?;
    git(dir, &["commit", "-m", message.trim()])?;
    Ok(())
}

/// What a commit message is written from: the diff's stat and the start of the diff itself
/// (staged or not, untracked files listed), against HEAD.
pub fn commit_context(dir: &Path, max_diff: usize) -> String {
    let stat = git(dir, &["diff", "HEAD", "--stat"]).unwrap_or_default();
    let mut diff = git(dir, &["diff", "HEAD"]).unwrap_or_default();
    if diff.len() > max_diff {
        let mut end = max_diff;
        while !diff.is_char_boundary(end) {
            end -= 1;
        }
        diff.truncate(end);
        diff.push_str("\n[diff truncated]");
    }
    let untracked = git(dir, &["ls-files", "--others", "--exclude-standard"]).unwrap_or_default();
    let mut out = format!("{}\n", stat.trim());
    if !untracked.trim().is_empty() {
        out.push_str(&format!("\nNew files:\n{}\n", untracked.trim()));
    }
    out.push_str(&format!("\n{diff}"));
    out
}

/// Push the branch to origin and track it.
pub fn push(wt: &Worktree) -> Result<()> {
    if git(&wt.path, &["remote"])
        .unwrap_or_default()
        .lines()
        .all(|r| r.trim() != "origin")
    {
        bail!(said!("git-no-origin"));
    }
    git(&wt.path, &["push", "-u", "origin", &wt.branch]).map(|_| ())
}

/// The project's origin is on GitHub (pull requests go through `gh`).
pub fn github_origin(repo: &Path) -> bool {
    git(repo, &["remote", "get-url", "origin"]).is_ok_and(|u| u.contains("github.com"))
}

fn gh_at(bin: &Path, dir: &Path, args: &[&str]) -> Result<String> {
    let out = crate::procs::command(bin)
        .args(args)
        .current_dir(dir)
        .env("PATH", crate::detect::login_path())
        .env("GH_PROMPT_DISABLED", "1")
        .output()?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
    } else {
        Err(anyhow!("{}", String::from_utf8_lossy(&out.stderr).trim()))
    }
}

/// Why a pull request can't be opened from here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrBlock {
    /// There's no GitHub CLI to open one with.
    NoGh,
    /// `origin` isn't a GitHub repository.
    NotGithub,
    /// The GitHub CLI has no login.
    SignedOut,
}

impl PrBlock {
    /// What to tell the user, in a sentence that says what to do about it.
    pub fn explain(self) -> Said {
        match self {
            PrBlock::NoGh => said!("git-pr-needs-gh"),
            PrBlock::NotGithub => said!("git-pr-needs-origin"),
            PrBlock::SignedOut => said!("git-gh-signed-out"),
        }
    }
}

/// What stands in the way of opening a pull request for `repo`'s branch, if anything: no `gh`,
/// an origin that isn't on GitHub, or a `gh` with no login (`gh auth token`: answered from the
/// local config, with no request to GitHub).
pub fn pr_block(repo: &Path) -> Option<PrBlock> {
    pr_block_with(crate::detect::which("gh").as_deref(), repo)
}

fn pr_block_with(gh: Option<&Path>, repo: &Path) -> Option<PrBlock> {
    let Some(gh) = gh else {
        return Some(PrBlock::NoGh);
    };
    if !github_origin(repo) {
        return Some(PrBlock::NotGithub);
    }
    gh_at(gh, repo, &["auth", "token"])
        .is_err()
        .then_some(PrBlock::SignedOut)
}

/// The open pull request for the branch, if there is one.
pub fn find_pr(wt: &Worktree) -> Option<String> {
    find_pr_with(&crate::detect::which("gh")?, wt)
}

fn find_pr_with(gh: &Path, wt: &Worktree) -> Option<String> {
    gh_at(
        gh,
        &wt.path,
        &[
            "pr",
            "view",
            &wt.branch,
            "--json",
            "url,state",
            "--jq",
            "select(.state == \"OPEN\") | .url",
        ],
    )
    .ok()
    .filter(|u| u.starts_with("http"))
}

/// Push the branch and open a pull request into its base. Returns the pull request's URL.
pub fn create_pr(wt: &Worktree, title: &str, body: &str) -> Result<String> {
    // Before the push: a branch pushed for a pull request that then can't be opened is a surprise.
    if let Some(block) = pr_block_with(crate::detect::which("gh").as_deref(), &wt.path) {
        bail!(block.explain());
    }
    let bin = crate::detect::which("gh").context("The GitHub CLI (gh) isn't installed.")?;
    create_pr_with(&bin, wt, title, body)
}

fn create_pr_with(gh: &Path, wt: &Worktree, title: &str, body: &str) -> Result<String> {
    push(wt)?;
    let out = gh_at(
        gh,
        &wt.path,
        &[
            "pr", "create", "--head", &wt.branch, "--base", &wt.base, "--title", title, "--body",
            body,
        ],
    )?;
    // gh says what it did, then the link, last.
    out.lines()
        .rev()
        .find(|l| l.starts_with("http"))
        .map(str::to_string)
        .ok_or_else(|| anyhow!("gh didn't say where the pull request is: {out}"))
}

/// Subjects of the branch's own commits, oldest first (for a pull request's description).
pub fn commit_subjects(wt: &Worktree) -> Vec<String> {
    git(
        &wt.path,
        &[
            "log",
            "--reverse",
            "--format=%s",
            &format!("{}..HEAD", wt.base),
        ],
    )
    .map(|s| s.lines().map(str::to_string).collect())
    .unwrap_or_default()
}

/// Why the thread's branch can't be merged into its base right now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MergeBlock {
    /// The project folder is on another branch (or none).
    NotOnBase { current: Option<String> },
    /// The project folder has changes of its own.
    BaseDirty,
    /// The worktree has changes that aren't committed: they wouldn't be merged.
    Uncommitted(usize),
    /// The base has every commit of the branch already.
    NothingToMerge,
    /// Merging conflicts in these files; nothing was changed.
    Conflicts(Vec<String>),
}

impl MergeBlock {
    pub fn explain(&self, base: &str) -> Said {
        match self {
            MergeBlock::NotOnBase {
                current: Some(current),
            } => said!("git-merge-elsewhere", current = current, base = base),
            MergeBlock::NotOnBase { current: None } => said!("git-merge-no-branch", base = base),
            MergeBlock::BaseDirty => said!("git-merge-base-dirty", base = base),
            MergeBlock::Uncommitted(n) => said!("git-merge-uncommitted", count = *n),
            MergeBlock::NothingToMerge => said!("git-merge-nothing", base = base),
            MergeBlock::Conflicts(files) => {
                said!("git-merge-conflicts", base = base, files = files.join(", "))
            }
        }
    }
}

/// What stands in the way of merging `wt` into its base in the project folder, if anything
/// (conflicts only show when merging).
pub fn merge_check(repo: &Path, wt: &Worktree) -> Option<MergeBlock> {
    let current = git(repo, &["symbolic-ref", "--short", "-q", "HEAD"])
        .ok()
        .map(|b| b.trim().to_string())
        .filter(|b| !b.is_empty());
    if current.as_deref() != Some(wt.base.as_str()) {
        return Some(MergeBlock::NotOnBase { current });
    }
    if !git(repo, &["status", "--porcelain", "--untracked-files=no"])
        .unwrap_or_default()
        .trim()
        .is_empty()
    {
        return Some(MergeBlock::BaseDirty);
    }
    let uncommitted = git(&wt.path, &["status", "--porcelain", "-uall"])
        .map(|s| s.lines().count())
        .unwrap_or(0);
    if uncommitted > 0 {
        return Some(MergeBlock::Uncommitted(uncommitted));
    }
    if ok(repo, &["merge-base", "--is-ancestor", &wt.branch, &wt.base]) {
        return Some(MergeBlock::NothingToMerge);
    }
    None
}

/// Merge the thread's branch into its base, in the project folder. `Ok(Err(..))`: it didn't,
/// and why; a merge that conflicts is undone.
pub fn merge(repo: &Path, wt: &Worktree) -> Result<std::result::Result<(), MergeBlock>> {
    if let Some(block) = merge_check(repo, wt) {
        return Ok(Err(block));
    }
    match git(repo, &["merge", "--no-edit", &wt.branch]) {
        Ok(_) => Ok(Ok(())),
        Err(e) => {
            let conflicted: Vec<String> = git(repo, &["diff", "--name-only", "--diff-filter=U"])
                .unwrap_or_default()
                .lines()
                .map(str::to_string)
                .collect();
            if conflicted.is_empty() {
                return Err(e);
            }
            git(repo, &["merge", "--abort"])?;
            Ok(Err(MergeBlock::Conflicts(conflicted)))
        }
    }
}

/// The branch's commits are all in its base.
pub fn is_merged(repo: &Path, wt: &Worktree) -> bool {
    ok(repo, &["merge-base", "--is-ancestor", &wt.branch, &wt.base])
}

/// What removing a worktree would lose.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Removal {
    /// Files with changes that aren't committed (gone with the folder).
    pub uncommitted: usize,
    /// Commits on the branch that its base doesn't have (kept unless the branch is deleted).
    pub unmerged: usize,
    /// The folder is already gone.
    pub missing: bool,
}

pub fn removal(repo: &Path, wt: &Worktree) -> Removal {
    let missing = wt.is_missing();
    let uncommitted = if missing {
        0
    } else {
        git(&wt.path, &["status", "--porcelain", "-uall"])
            .map(|s| s.lines().count())
            .unwrap_or(0)
    };
    let unmerged = if branch_exists(repo, &wt.branch) {
        count(
            repo,
            &[
                "rev-list",
                "--count",
                &format!("{}..{}", wt.base, wt.branch),
            ],
        )
    } else {
        0
    };
    Removal {
        uncommitted,
        unmerged,
        missing,
    }
}

/// Remove the worktree's folder and, when its commits are all in the base (or
/// `delete_unmerged`), its branch. `discard_uncommitted` is how many uncommitted changes the user
/// agreed to lose: more than that (the agent wrote more since they were asked) and nothing is
/// removed. Returns whether the branch was deleted.
pub fn remove(
    repo: &Path,
    wt: &Worktree,
    discard_uncommitted: usize,
    delete_unmerged: bool,
) -> Result<bool> {
    let check = removal(repo, wt);
    if check.uncommitted > discard_uncommitted {
        bail!(
            "The worktree has {} now{}. Nothing was removed.",
            changes(check.uncommitted),
            if discard_uncommitted == 0 {
                String::new()
            } else {
                format!(", not the {discard_uncommitted} you agreed to lose")
            }
        );
    }
    if !check.missing {
        let path = wt.path.to_string_lossy();
        let mut args = vec!["worktree", "remove"];
        if check.uncommitted > 0 {
            args.push("--force");
        }
        args.push(&path);
        git(repo, &args)?;
    }
    let _ = git(repo, &["worktree", "prune"]);
    // Leave no empty `<repo>` folder behind (`remove_dir` leaves one with other worktrees be).
    if let Some(parent) = wt.path.parent() {
        let _ = std::fs::remove_dir(parent);
    }
    if !branch_exists(repo, &wt.branch) || !(delete_unmerged || is_merged(repo, wt)) {
        return Ok(false);
    }
    // `-D`: whether it's merged was checked against its base just now. `-d` would check it
    // against its upstream or whatever the project folder has checked out instead, and refuse a
    // branch that's in its base but was pushed before its last commit. The folder's gone by
    // now; a branch that won't go is just kept.
    Ok(git(repo, &["branch", "-D", &wt.branch]).is_ok())
}

fn changes(n: usize) -> String {
    format!(
        "{n} uncommitted {}",
        if n == 1 { "change" } else { "changes" }
    )
}

/// The checkout `dir` is in: the nearest folder up with a `.git` (a linked worktree's own
/// folder, unlike `store::project_root`), else `dir` itself.
pub fn checkout_root(dir: &Path) -> PathBuf {
    dir.ancestors()
        .find(|d| d.join(".git").exists())
        .unwrap_or(dir)
        .to_path_buf()
}

/// The main checkout a linked worktree belongs to (`None` for anything else).
pub fn main_checkout(dir: &Path) -> Option<PathBuf> {
    // (Only a plain file: reading a pipe would wait for someone to write to it.)
    let read = |file: PathBuf| {
        (file.is_file().then_some(file)).and_then(|file| std::fs::read_to_string(file).ok())
    };
    let dot_git = read(dir.join(".git"))?;
    let gitdir = PathBuf::from(dot_git.trim().strip_prefix("gitdir:")?.trim());
    let gitdir = if gitdir.is_absolute() {
        gitdir
    } else {
        dir.join(gitdir)
    };
    // Submodules have a `.git` file too, without `commondir`.
    let relative = read(gitdir.join("commondir"))?;
    // `commondir` is relative (`../..`): resolve it by hand, keeping the path as git wrote it.
    let mut common = PathBuf::new();
    for c in gitdir.join(relative.trim()).components() {
        match c {
            Component::ParentDir => _ = common.pop(),
            Component::CurDir => {}
            other => common.push(other),
        }
    }
    (common.file_name()? == ".git")
        .then(|| common.parent().map(Path::to_path_buf))
        .flatten()
        .filter(|p| p.exists())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// With no git on the computer, starting a worktree says how to get git, not that the
    /// repository has no commits (which is what any failed `rev-parse HEAD` used to say).
    #[test]
    fn no_git_is_not_a_repository_without_commits() {
        let missing = no_head(anyhow::Error::new(crate::git::GitMissing));
        assert_eq!(missing.to_string(), crate::git::GitMissing.to_string());
        let empty = no_head(anyhow!("fatal: needed a single revision"));
        assert!(
            empty
                .to_string()
                .starts_with("The repository has no commits yet"),
            "{empty}"
        );
    }

    /// A copied file never goes through a link the checked out files have in its place.
    #[cfg(unix)]
    #[test]
    fn copied_files_never_leave_the_worktree() {
        let root = tmp().join("links");
        let (repo, wt, out) = (root.join("repo"), root.join("wt"), root.join("out"));
        for d in [&repo.join("config"), &wt, &out] {
            std::fs::create_dir_all(d).unwrap();
        }
        git(&repo, &["init", "-q"]).unwrap();
        std::fs::write(repo.join(".gitignore"), ".env\n").unwrap();
        std::fs::write(repo.join(".env"), "A=1\n").unwrap();
        std::fs::write(repo.join("config/.env"), "B=1\n").unwrap();
        std::os::unix::fs::symlink(&out, wt.join("config")).unwrap();
        let copied = copy_files(&repo, &wt, &[".env".into(), "config/.env".into()]);
        assert_eq!(copied.files, [".env"]);
        assert!(!out.join(".env").exists());
    }

    /// Make `link` a symbolic link to `to`. False on a Windows that doesn't let this process make
    /// one (it takes Developer Mode or an administrator, which CI's is).
    fn symlink(to: impl AsRef<Path>, link: PathBuf) -> bool {
        #[cfg(unix)]
        std::os::unix::fs::symlink(to, link).unwrap();
        #[cfg(windows)]
        {
            use std::os::windows::fs::{symlink_dir, symlink_file};
            let windows = |p: &Path| PathBuf::from(p.to_string_lossy().replace('/', "\\"));
            let (to, link) = (windows(to.as_ref()), windows(&link));
            let made = match link.parent().unwrap().join(&to).is_dir() {
                true => symlink_dir(&to, &link),
                false => symlink_file(&to, &link),
            };
            if let Err(e) = made {
                // 1314: a privilege this process hasn't got.
                assert_eq!(e.raw_os_error(), Some(1314), "{e}");
                eprintln!("symbolic links need Developer Mode or an administrator here; skipped");
                return false;
            }
        }
        true
    }

    /// Only the project's own files are copied: a link is followed inside the project, not out.
    #[test]
    fn copied_files_are_the_projects_own() {
        let root = tmp().join("own-files");
        let (repo, wt, out) = (root.join("repo"), root.join("wt"), root.join("out"));
        for d in [&repo.join("apps/web"), &repo.join("local/deep"), &wt, &out] {
            std::fs::create_dir_all(d).unwrap();
        }
        if !symlink("nowhere", repo.join(".env.gone")) {
            return;
        }
        git(&repo, &["init", "-q"]).unwrap();
        std::fs::write(repo.join(".gitignore"), ".env*\nlocal\nshared\n").unwrap();
        std::fs::write(out.join("theirs"), "elsewhere\n").unwrap();
        std::fs::write(repo.join(".env"), "A=1\n").unwrap();
        // To the project's own file, by a relative link and an absolute one.
        symlink("../../.env", repo.join("apps/web/.env"));
        symlink(repo.join(".env"), repo.join(".env.same"));
        // Out of it: a file, by way of another link, and a folder. (`.env.gone` leads nowhere.)
        symlink(out.join("theirs"), repo.join(".env.local"));
        symlink(".env.local", repo.join(".env.twice"));
        symlink(&out, repo.join("shared"));
        // The same in a folder that's copied whole, between files of its own, and a link to a
        // folder of the project's.
        std::fs::write(repo.join("local/a"), "a\n").unwrap();
        symlink(out.join("theirs"), repo.join("local/b"));
        symlink(&out, repo.join("local/c"));
        symlink("../.env", repo.join("local/d"));
        symlink("deep", repo.join("local/f"));
        symlink("nowhere", repo.join("local/g"));
        symlink("deep", repo.join("local/h"));
        std::fs::write(repo.join("local/deep/e"), "e\n").unwrap();
        std::fs::write(repo.join(".env.up"), "up\n").unwrap();
        let entries = [
            ".env",
            "apps/web/.env",
            ".env.same",
            ".env.local",
            ".env.twice",
            "shared",
            "shared/theirs",
            ".env.gone",
            "local/b",
            "local",
            // By itself it's wanted as the folder it leads to.
            "local/h/",
            "apps/web/../../.env.up",
            "../out/theirs",
            "../out/theirs",
            "../out/nothing",
        ]
        .map(String::from);
        let copied = copy_files(&repo, &wt, &entries);
        assert_eq!(
            copied.files,
            [
                ".env",
                "apps/web/.env",
                ".env.same",
                "local",
                "local/h/",
                "apps/web/../../.env.up"
            ]
        );
        // What leads out is said, and what leads nowhere isn't.
        let mut left_out = copied.left_out;
        left_out.sort();
        assert_eq!(
            left_out,
            [
                "../out/theirs",
                ".env.local",
                ".env.twice",
                "local/b",
                "local/c",
                "local/f",
                "shared",
                "shared/theirs"
            ]
        );
        for (file, text) in [
            (".env", "A=1\n"),
            ("apps/web/.env", "A=1\n"),
            (".env.same", "A=1\n"),
            ("local/a", "a\n"),
            ("local/d", "A=1\n"),
            ("local/deep/e", "e\n"),
            ("local/h/e", "e\n"),
            (".env.up", "up\n"),
        ] {
            let at = wt.join(file);
            assert_eq!(std::fs::read_to_string(&at).unwrap(), text, "{file}");
            assert!(!at.symlink_metadata().unwrap().is_symlink(), "{file}");
        }
        for file in [
            ".env.local",
            ".env.twice",
            "shared",
            "local/b",
            "local/c",
            "local/f",
            "local/g",
        ] {
            assert!(wt.join(file).symlink_metadata().is_err(), "{file}");
        }
    }

    /// `..` after a link is the folder above the one it leads to, as for any program: the file of
    /// that name in the project isn't the one the list means.
    #[cfg(unix)]
    #[test]
    fn a_path_back_out_of_a_link_is_not_another_file() {
        use std::os::unix::fs::symlink;
        let root = tmp().join("back-out-of-a-link");
        let (repo, wt) = (root.join("repo"), root.join("wt"));
        for d in [&repo.join("sub/deep"), &root.join("out/child"), &wt] {
            std::fs::create_dir_all(d).unwrap();
        }
        git(&repo, &["init", "-q"]).unwrap();
        std::fs::write(repo.join(".gitignore"), "notes*\nlocal\n").unwrap();
        std::fs::write(repo.join("notes"), "the project's\n").unwrap();
        std::fs::write(repo.join("notes-2"), "2\n").unwrap();
        std::fs::write(root.join("out/notes"), "another\n").unwrap();
        symlink("../out/child", repo.join("alias")).unwrap();
        let list = |entries: &[&str]| {
            let entries: Vec<String> = entries.iter().map(|e| e.to_string()).collect();
            copy_files(&repo, &wt, &entries)
        };
        let copied = list(&["alias/../notes", "gone/../notes"]);
        assert!(copied.files.is_empty(), "{copied:?}");
        assert_eq!(copied.left_out, ["alias/../notes"]);
        assert!(!wt.join("notes").exists());
        // Said even where the project's own is copied; through a real folder it's the same file.
        let copied = list(&["notes", "alias/../notes", "sub/deep/../../notes-2"]);
        assert_eq!(copied.files, ["notes", "sub/deep/../../notes-2"]);
        assert_eq!(copied.left_out, ["alias/../notes"]);
        assert_eq!(
            std::fs::read_to_string(wt.join("notes")).unwrap(),
            "the project's\n"
        );
        // What's left out is named as it's called.
        std::fs::create_dir_all(repo.join("local")).unwrap();
        symlink(root.join("out/notes"), repo.join("local/x\\y")).unwrap();
        assert_eq!(list(&["local"]).left_out, ["local/x\\y"]);
    }

    /// One file is one file, however the list spells it.
    #[cfg(unix)]
    #[test]
    fn a_file_listed_twice_in_other_words_counts_once() {
        use std::os::unix::fs::symlink;
        let root = tmp().join("spelled-twice");
        let (repo, wt) = (root.join("repo"), root.join("wt"));
        for d in [&repo.join("local/deep"), &wt] {
            std::fs::create_dir_all(d).unwrap();
        }
        git(&repo, &["init", "-q"]).unwrap();
        std::fs::write(repo.join(".gitignore"), "local\n.env\n").unwrap();
        std::fs::write(repo.join("local/deep/e"), "e\n").unwrap();
        std::fs::write(root.join("theirs"), "x\n").unwrap();
        symlink("deep", repo.join("local/h")).unwrap();
        symlink("../theirs", repo.join(".env")).unwrap();
        let entries = [
            "local",
            "./local/h/",
            ".env",
            "./.env",
            "../theirs",
            "./../theirs",
        ]
        .map(String::from);
        let copied = copy_files(&repo, &wt, &entries);
        assert_eq!(copied.files, ["local", "./local/h/"]);
        assert_eq!(copied.left_out, [".env", "../theirs"]);
        assert!(wt.join("local/h/e").exists());
    }

    /// The same for a Windows junction, which needs no rights to make.
    #[cfg(windows)]
    #[test]
    fn copied_files_dont_come_through_a_junction() {
        let root = tmp().join("junction");
        let (repo, wt, out) = (root.join("repo"), root.join("wt"), root.join("out"));
        for d in [&repo.join("local/deep"), &wt, &out] {
            std::fs::create_dir_all(d).unwrap();
        }
        git(&repo, &["init", "-q"]).unwrap();
        std::fs::write(repo.join(".gitignore"), "local\nshared\n").unwrap();
        std::fs::write(repo.join("local/a"), "a\n").unwrap();
        std::fs::write(out.join("theirs"), "elsewhere\n").unwrap();
        let local = repo.join("local");
        for (link, to) in [
            (repo.join("shared"), &out),
            (local.join("b"), &out),
            (local.join("f"), &local.join("deep")),
        ] {
            let made = crate::procs::command("cmd")
                .args(["/d", "/c", "mklink", "/J"])
                .args([&link, to])
                .output()
                .unwrap();
            assert!(made.status.success(), "{made:?}");
        }
        let entries = ["local", "shared", "shared/theirs"].map(String::from);
        let mut copied = copy_files(&repo, &wt, &entries);
        copied.left_out.sort();
        assert_eq!(copied.files, ["local"]);
        assert_eq!(
            copied.left_out,
            ["local/b", "local/f", "shared", "shared/theirs"]
        );
        assert!(wt.join("local/a").exists());
        for link in ["local/b", "local/f", "shared"] {
            assert!(!wt.join(link).exists(), "{link}");
        }
    }

    /// This test run's temp folder: repos, their worktrees and remotes all live in it. Folders
    /// earlier runs left are cleared on first use.
    fn tmp() -> PathBuf {
        static DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
        DIR.get_or_init(|| {
            const PREFIX: &str = "trek-worktree-tests-";
            let hour_ago = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
            for e in std::fs::read_dir(std::env::temp_dir())
                .into_iter()
                .flatten()
                .flatten()
            {
                let old = e
                    .metadata()
                    .and_then(|m| m.modified())
                    .is_ok_and(|t| t < hour_ago);
                if old && e.file_name().to_string_lossy().starts_with(PREFIX) {
                    let _ = std::fs::remove_dir_all(e.path());
                }
            }
            std::env::temp_dir().join(format!("{PREFIX}{}", std::process::id()))
        })
        .clone()
    }

    fn worktrees() -> PathBuf {
        tmp().join("worktrees")
    }

    fn create(repo: &Path, hint: &str, copy: &[String]) -> Result<Worktree> {
        super::create(&worktrees(), repo, hint, copy)
    }

    /// A repo in a temp folder with one commit on `main`; nothing outside it is touched.
    fn repo(name: &str) -> PathBuf {
        let dir = tmp()
            .join("repos")
            .join(format!("{name}-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&dir).unwrap();
        // `core.autocrlf=false`: Git for Windows defaults to true, which would hand the tests CRLF files.
        for args in [
            &["init", "-q", "-b", "main"][..],
            &["config", "core.autocrlf", "false"],
            &["config", "user.email", "t@example.com"],
            &["config", "user.name", "T"],
            &["config", "commit.gpgsign", "false"],
        ] {
            git(&dir, args).unwrap();
        }
        write(&dir, "README.md", "hello\n");
        write(&dir, "src/lib.rs", "fn a() {}\n");
        write(&dir, ".gitignore", ".env\n.env.local\nsecrets/\n");
        git(&dir, &["add", "-A"]).unwrap();
        git(&dir, &["commit", "-qm", "init"]).unwrap();
        dir
    }

    /// The folder as git spells it: symlinks resolved (`/tmp` is `/private/tmp` on macOS), and on
    /// Windows without the `\\?\` prefix `canonicalize` adds, which git never writes.
    fn real_path(p: &Path) -> PathBuf {
        let real = p.canonicalize().unwrap();
        let text = real.to_string_lossy();
        match text.strip_prefix(r"\\?\") {
            Some(plain) if !plain.starts_with("UNC\\") => PathBuf::from(plain),
            _ => real,
        }
    }

    fn write(dir: &Path, rel: &str, text: &str) {
        let p = dir.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    fn statuses(r: &Review) -> Vec<(String, char)> {
        r.files.iter().map(|f| (f.path.clone(), f.status)).collect()
    }

    #[test]
    fn slugs_are_short_branch_safe_words() {
        assert_eq!(
            slug("Fix the login bug, please!"),
            "fix-the-login-bug-please"
        );
        assert_eq!(
            slug("Ünïcode → only ascii words survive"),
            "n-code-only-ascii-words-survive"
        );
        assert_eq!(slug("   "), "thread");
        assert_eq!(
            slug("a-really-long-description-that-goes-on-and-on-forever"),
            "a-really-long-description-that"
        );
        assert!(slug(&"x".repeat(100)).len() <= 32);
    }

    #[test]
    fn a_worktree_starts_on_its_own_branch_with_the_env_files() {
        let r = repo("create");
        write(&r, ".env", "KEY=1\n");
        write(&r, "secrets/token", "abc\n");
        // Untracked but not ignored: it would turn up as the thread's change, and get committed.
        write(&r, "local.cfg", "secret\n");
        let copy = vec![
            ".env".into(),
            ".env.local".into(),
            "secrets".into(),
            "../escape".into(),
            "local.cfg".into(),
            "README.md".into(),
        ];
        let wt = create(&r, "Add a verbose flag", &copy).unwrap();
        assert_eq!(wt.branch, "trek/add-a-verbose-flag");
        assert_eq!(wt.base, "main");
        assert!(
            wt.path
                .starts_with(worktrees().join(r.file_name().unwrap()))
        );
        assert_eq!(
            std::fs::read_to_string(wt.path.join(".env")).unwrap(),
            "KEY=1\n"
        );
        assert_eq!(
            std::fs::read_to_string(wt.path.join("secrets/token")).unwrap(),
            "abc\n"
        );
        assert!(!wt.path.join(".env.local").exists());
        assert!(!wt.path.join("local.cfg").exists());
        assert_eq!(
            git(&wt.path, &["branch", "--show-current"]).unwrap().trim(),
            "trek/add-a-verbose-flag"
        );
        assert_eq!(main_checkout(&wt.path).unwrap(), real_path(&r));
        assert_eq!(main_checkout(&r), None);
        assert_eq!(checkout_root(&wt.path.join("src")), wt.path);
        // The same words again get a branch of their own.
        let again = create(&r, "Add a verbose flag", &[]).unwrap();
        assert_eq!(again.branch, "trek/add-a-verbose-flag-2");
        // The copied env files are ignored: the new worktree has nothing to review.
        assert!(review(&wt).unwrap().files.is_empty());
    }

    #[test]
    fn worktrees_need_a_branch_with_commits() {
        let empty = tmp().join(format!("empty-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&empty).unwrap();
        git(&empty, &["init", "-q"]).unwrap();
        assert!(
            create(&empty, "x", &[])
                .unwrap_err()
                .to_string()
                .contains("no commits")
        );
        let r = repo("detached");
        git(&r, &["checkout", "-q", "--detach"]).unwrap();
        assert!(
            create(&r, "x", &[])
                .unwrap_err()
                .to_string()
                .contains("detached")
        );
    }

    #[test]
    fn review_covers_commits_and_uncommitted_and_untracked_work() {
        let r = repo("review");
        let wt = create(&r, "review", &[]).unwrap();
        // Committed on the branch.
        write(&wt.path, "src/lib.rs", "fn a() {}\nfn b() {}\n");
        write(&wt.path, "docs/new.md", "one\ntwo\n");
        commit(&wt.path, "Add b and docs").unwrap();
        // Staged, unstaged and untracked.
        std::fs::remove_file(wt.path.join("README.md")).unwrap();
        write(&wt.path, "docs/new.md", "one\ntwo\nthree\n");
        write(&wt.path, "notes.txt", "a\nb\nc\n");
        write(&wt.path, "staged.txt", "s\n");
        git(&wt.path, &["add", "staged.txt"]).unwrap();
        // The base moves on meanwhile.
        write(&r, "other.txt", "x\n");
        commit(&r, "Elsewhere").unwrap();

        let rv = review(&wt).unwrap();
        assert_eq!(
            statuses(&rv),
            [
                ("README.md".into(), 'D'),
                ("docs/new.md".into(), 'A'),
                ("notes.txt".into(), 'U'),
                ("src/lib.rs".into(), 'M'),
                ("staged.txt".into(), 'A')
            ]
        );
        let lib = rv.files.iter().find(|f| f.path == "src/lib.rs").unwrap();
        assert_eq!((lib.additions, lib.deletions), (1, 0));
        assert_eq!(
            rv.files
                .iter()
                .find(|f| f.path == "notes.txt")
                .unwrap()
                .additions,
            3
        );
        assert_eq!((rv.ahead, rv.behind, rv.uncommitted), (1, 1, 4));
        assert_eq!(rv.unpushed, None);
        // The base's own commit isn't the thread's change.
        assert!(!rv.files.iter().any(|f| f.path == "other.txt"));
        assert!(file_diff(&wt, &rv.merge_base, lib).contains("+fn b() {}"));
        assert_eq!(
            file_diff(
                &wt,
                &rv.merge_base,
                rv.files.iter().find(|f| f.path == "notes.txt").unwrap()
            ),
            "+a\n+b\n+c"
        );
        assert!(commit_context(&wt.path, 10_000).contains("notes.txt"));
    }

    #[test]
    fn reverting_puts_each_kind_of_change_back_to_the_base() {
        let r = repo("revert");
        let wt = create(&r, "revert", &[]).unwrap();
        write(&wt.path, "src/lib.rs", "changed\n");
        write(&wt.path, "added.rs", "new\n");
        commit(&wt.path, "Change and add").unwrap();
        std::fs::remove_file(wt.path.join("README.md")).unwrap();
        write(&wt.path, "scratch.txt", "tmp\n");
        let rv = review(&wt).unwrap();
        for c in &rv.files {
            revert_file(&wt, &rv.merge_base, c).unwrap();
        }
        assert!(
            review(&wt).unwrap().files.is_empty(),
            "{:?}",
            review(&wt).unwrap().files
        );
        assert_eq!(
            std::fs::read_to_string(wt.path.join("src/lib.rs")).unwrap(),
            "fn a() {}\n"
        );
        assert_eq!(
            std::fs::read_to_string(wt.path.join("README.md")).unwrap(),
            "hello\n"
        );
        assert!(!wt.path.join("added.rs").exists() && !wt.path.join("scratch.txt").exists());
    }

    #[test]
    fn merging_needs_the_base_checked_out_and_clean() {
        let r = repo("merge");
        let wt = create(&r, "merge", &[]).unwrap();
        assert_eq!(merge_check(&r, &wt), Some(MergeBlock::NothingToMerge));
        write(&wt.path, "feature.rs", "f\n");
        assert_eq!(merge(&r, &wt).unwrap(), Err(MergeBlock::Uncommitted(1)));
        commit(&wt.path, "Feature").unwrap();
        // The project folder on another branch, then with changes of its own.
        git(&r, &["switch", "-qc", "side"]).unwrap();
        assert_eq!(
            merge(&r, &wt).unwrap(),
            Err(MergeBlock::NotOnBase {
                current: Some("side".into())
            })
        );
        git(&r, &["switch", "-q", "main"]).unwrap();
        write(&r, "README.md", "edited in the project folder\n");
        assert_eq!(merge(&r, &wt).unwrap(), Err(MergeBlock::BaseDirty));
        // Untracked files in the project folder don't block it.
        git(&r, &["checkout", "-q", "--", "README.md"]).unwrap();
        write(&r, "untracked.txt", "u\n");
        assert_eq!(merge(&r, &wt).unwrap(), Ok(()));
        assert!(r.join("feature.rs").exists());
        assert!(is_merged(&r, &wt));
        assert_eq!(merge_check(&r, &wt), Some(MergeBlock::NothingToMerge));
    }

    #[test]
    fn a_conflicting_merge_is_undone() {
        let r = repo("conflict");
        let wt = create(&r, "conflict", &[]).unwrap();
        write(&wt.path, "README.md", "theirs\n");
        commit(&wt.path, "Theirs").unwrap();
        write(&r, "README.md", "ours\n");
        commit(&r, "Ours").unwrap();
        assert_eq!(
            merge(&r, &wt).unwrap(),
            Err(MergeBlock::Conflicts(vec!["README.md".into()]))
        );
        assert_eq!(
            std::fs::read_to_string(r.join("README.md")).unwrap(),
            "ours\n"
        );
        assert!(
            git(&r, &["status", "--porcelain"])
                .unwrap()
                .trim()
                .is_empty()
        );
    }

    #[test]
    fn removing_keeps_unmerged_work_unless_told_otherwise() {
        let r = repo("remove");
        // Uncommitted work stops it.
        let wt = create(&r, "dirty", &[]).unwrap();
        write(&wt.path, "wip.txt", "wip\n");
        assert_eq!(
            removal(&r, &wt),
            Removal {
                uncommitted: 1,
                unmerged: 0,
                missing: false
            }
        );
        assert!(remove(&r, &wt, 0, false).is_err());
        assert!(wt.path.exists());
        // More than the user agreed to lose (the agent wrote another file since): kept.
        write(&wt.path, "more.txt", "more\n");
        assert!(
            remove(&r, &wt, 1, false)
                .unwrap_err()
                .to_string()
                .contains("2 uncommitted changes now")
        );
        assert!(wt.path.join("wip.txt").exists());
        // Discarded on request; nothing unmerged, so the branch goes too.
        assert!(remove(&r, &wt, 2, false).unwrap());
        assert!(!wt.path.exists() && !branch_exists(&r, &wt.branch));

        // Unmerged commits: the folder goes, the branch stays.
        let wt = create(&r, "unmerged", &[]).unwrap();
        write(&wt.path, "work.txt", "w\n");
        commit(&wt.path, "Work").unwrap();
        assert_eq!(removal(&r, &wt).unmerged, 1);
        assert!(!remove(&r, &wt, 0, false).unwrap());
        assert!(!wt.path.exists() && branch_exists(&r, &wt.branch));
        // Brought back from its branch, with its commit.
        assert!(wt.is_missing());
        add(&r, &wt, &[]).unwrap();
        assert!(!wt.is_missing() && wt.path.join("work.txt").exists());
        // Deleting the unmerged branch takes a yes.
        assert!(remove(&r, &wt, 0, true).unwrap());
        assert!(!branch_exists(&r, &wt.branch));
    }

    #[test]
    fn a_merged_branch_goes_whatever_its_upstream_or_the_checkout_say() {
        let r = repo("merged");
        let remote = tmp().join(format!("remote-{}.git", uuid::Uuid::new_v4().simple()));
        git(&r, &["init", "-q", "--bare", &remote.to_string_lossy()]).unwrap();
        git(&r, &["remote", "add", "origin", &remote.to_string_lossy()]).unwrap();
        // Pushed, then another commit, then merged: its upstream lags behind what's merged.
        let wt = create(&r, "pushed", &[]).unwrap();
        write(&wt.path, "a.txt", "a\n");
        commit(&wt.path, "A").unwrap();
        push(&wt).unwrap();
        write(&wt.path, "b.txt", "b\n");
        commit(&wt.path, "B").unwrap();
        assert_eq!(merge(&r, &wt).unwrap(), Ok(()));
        assert!(remove(&r, &wt, 0, false).unwrap());
        assert!(!branch_exists(&r, &wt.branch));
        // No upstream, merged into its base, but the project folder has moved to another branch.
        let wt = create(&r, "elsewhere", &[]).unwrap();
        write(&wt.path, "c.txt", "c\n");
        commit(&wt.path, "C").unwrap();
        assert_eq!(merge(&r, &wt).unwrap(), Ok(()));
        git(&r, &["switch", "-q", "-c", "side", "HEAD~1"]).unwrap();
        assert!(remove(&r, &wt, 0, false).unwrap());
        assert!(!branch_exists(&r, &wt.branch));
    }

    #[test]
    fn worktrees_planned_for_other_threads_are_taken() {
        let r = repo("taken");
        let first = plan(&worktrees(), &r, "same words", &[]).unwrap();
        // Not made yet, so only `taken` knows about it.
        let second = plan(&worktrees(), &r, "same words", std::slice::from_ref(&first)).unwrap();
        assert_eq!(
            (first.branch.as_str(), second.branch.as_str()),
            ("trek/same-words", "trek/same-words-2")
        );
        assert_ne!(first.path, second.path);
    }

    /// Enough files for git to write them several at once, all there and as committed.
    #[test]
    fn many_files_are_all_checked_out_with_the_users_own_setting_kept() {
        let r = repo("many");
        for n in 0..300 {
            write(&r, &format!("dir{}/file{n}.txt", n % 7), &format!("{n}\n"));
        }
        git(&r, &["add", "."]).unwrap();
        git(&r, &["commit", "-qm", "many"]).unwrap();
        // (Whoever runs this may have set it for all their repositories.)
        let theirs = ok(&r, &["config", "--get", "checkout.workers"]);
        assert_eq!(checkout_workers(&r).is_none(), theirs);
        let wt = create(&r, "many", &[]).unwrap();
        assert_eq!(git(&wt.path, &["status", "--porcelain"]).unwrap(), "");
        assert_eq!(
            std::fs::read_to_string(wt.path.join("dir5/file299.txt")).unwrap(),
            "299\n"
        );
        git(&r, &["config", "checkout.workers", "1"]).unwrap();
        assert_eq!(checkout_workers(&r), None);
    }

    #[test]
    fn a_vanished_worktree_is_missing_and_comes_back() {
        let r = repo("missing");
        let wt = create(&r, "missing", &[]).unwrap();
        write(&r, ".env", "E=1\n");
        std::fs::remove_dir_all(&wt.path).unwrap();
        assert!(wt.is_missing());
        assert_eq!(
            removal(&r, &wt),
            Removal {
                uncommitted: 0,
                unmerged: 0,
                missing: true
            }
        );
        add(&r, &wt, &default_copy()).unwrap();
        assert!(!wt.is_missing());
        assert!(wt.path.join(".env").exists());
        // Gone with its branch: it starts again from the base.
        std::fs::remove_dir_all(&wt.path).unwrap();
        git(&r, &["worktree", "prune"]).unwrap();
        git(&r, &["branch", "-D", &wt.branch]).unwrap();
        add(&r, &wt, &[]).unwrap();
        assert_eq!(
            git(&wt.path, &["branch", "--show-current"]).unwrap().trim(),
            wt.branch
        );
        // A missing folder can still be removed: just its branch is tidied.
        std::fs::remove_dir_all(&wt.path).unwrap();
        assert!(remove(&r, &wt, 0, false).unwrap());
    }

    /// A stand-in for `gh`: records its arguments, says what the real one says.
    /// `sh` is the script's body for a shell, `cmd` the same for `cmd.exe`.
    fn fake_gh(dir: &Path, sh: &str, cmd: &str) -> PathBuf {
        let id = uuid::Uuid::new_v4().simple();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let bin = dir.join(format!("gh-{id}"));
            std::fs::write(
                &bin,
                format!(
                    "#!/bin/sh\nprintf '%s\\n' \"$@\" > \"{}.args\"\n{sh}\n",
                    bin.display()
                ),
            )
            .unwrap();
            std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
            let _ = cmd;
            bin
        }
        #[cfg(windows)]
        {
            let bin = dir.join(format!("gh-{id}.cmd"));
            // One argument per line, as the shell version prints them (`%~1` drops the quotes).
            // Only for `pr create`: cmd.exe expands an argument into the line it parses, so the
            // `--jq` filter of `pr view` (quotes, `|`) would run as commands.
            let script = format!(
                "@echo off\r\ntype nul > \"{args}.args\"\r\nif not \"%~2\"==\"create\" goto done\r\n:next\r\nif \"%~1\"==\"\" goto done\r\n>> \"{args}.args\" echo %~1\r\nshift\r\ngoto next\r\n:done\r\n{body}\r\n",
                args = bin.display(),
                body = cmd.replace('\n', "\r\n"),
            );
            let _ = sh;
            std::fs::write(&bin, script).unwrap();
            bin
        }
    }

    #[test]
    fn pull_requests_go_through_gh() {
        let r = repo("pr");
        let remote = tmp().join(format!("remote-{}.git", uuid::Uuid::new_v4().simple()));
        git(&r, &["init", "-q", "--bare", &remote.to_string_lossy()]).unwrap();
        git(&r, &["remote", "add", "origin", &remote.to_string_lossy()]).unwrap();
        let wt = create(&r, "pr", &[]).unwrap();
        write(&wt.path, "x.txt", "x\n");
        commit(&wt.path, "X").unwrap();
        let gh = fake_gh(
            &tmp(),
            "echo 'Creating pull request for trek/pr into main'\necho\necho https://github.com/o/r/pull/7",
            "echo Creating pull request for trek/pr into main\necho.\necho https://github.com/o/r/pull/7",
        );
        let url = create_pr_with(&gh, &wt, "Add x", "Body").unwrap();
        assert_eq!(url, "https://github.com/o/r/pull/7");
        let args = std::fs::read_to_string(format!("{}.args", gh.display())).unwrap();
        assert_eq!(
            args.lines().collect::<Vec<_>>(),
            [
                "pr", "create", "--head", "trek/pr", "--base", "main", "--title", "Add x",
                "--body", "Body"
            ]
        );
        // Pushed first, with its upstream set.
        assert_eq!(review(&wt).unwrap().unpushed, Some(0));
        // gh failing, or saying nothing useful, is an error with its words.
        assert!(
            create_pr_with(
                &fake_gh(
                    &tmp(),
                    "echo 'no access' >&2; exit 1",
                    "echo no access 1>&2\nexit /b 1"
                ),
                &wt,
                "t",
                "b"
            )
            .unwrap_err()
            .to_string()
            .contains("no access")
        );
        assert!(create_pr_with(&fake_gh(&tmp(), "echo done", "echo done"), &wt, "t", "b").is_err());
        // The open one is found; none (or a closed one: gh prints nothing) is none.
        assert_eq!(
            find_pr_with(
                &fake_gh(
                    &tmp(),
                    "echo https://github.com/o/r/pull/7",
                    "echo https://github.com/o/r/pull/7"
                ),
                &wt
            )
            .as_deref(),
            Some("https://github.com/o/r/pull/7")
        );
        assert_eq!(find_pr_with(&fake_gh(&tmp(), "true", "rem"), &wt), None);
        assert_eq!(
            find_pr_with(
                &fake_gh(
                    &tmp(),
                    "echo 'no pull requests found' >&2; exit 1",
                    "echo no pull requests found 1>&2\nexit /b 1"
                ),
                &wt
            ),
            None
        );
    }

    #[test]
    fn pushing_needs_an_origin() {
        let r = repo("push");
        let wt = create(&r, "push", &[]).unwrap();
        assert!(push(&wt).unwrap_err().to_string().contains("no origin"));
        assert!(!github_origin(&r));
        // A local bare repo stands in for the remote.
        let remote = tmp().join(format!("remote-{}.git", uuid::Uuid::new_v4().simple()));
        git(&r, &["init", "-q", "--bare", &remote.to_string_lossy()]).unwrap();
        git(&r, &["remote", "add", "origin", &remote.to_string_lossy()]).unwrap();
        write(&wt.path, "x.txt", "x\n");
        commit(&wt.path, "X").unwrap();
        push(&wt).unwrap();
        assert_eq!(review(&wt).unwrap().unpushed, Some(0));
        assert!(git(&remote, &["show-ref", "--verify", "refs/heads/trek/push"]).is_ok());
        assert_eq!(commit_subjects(&wt), ["X"]);
    }

    #[test]
    fn an_untracked_file_too_big_or_not_text_is_named_not_read() {
        let r = repo("big-untracked");
        let wt = create(&r, "big", &[]).unwrap();
        write(&wt.path, "small.txt", "a\nb\n");
        std::fs::write(wt.path.join("blob.bin"), [0xff_u8, 0xfe, 0, 1]).unwrap();
        // One byte over the cap: never read (it would be gigabytes in real life).
        let big = std::fs::File::create(wt.path.join("data.csv")).unwrap();
        big.set_len(UNTRACKED_READ + 1).unwrap();
        let rv = review(&wt).unwrap();
        let lines = |p: &str| rv.files.iter().find(|f| f.path == p).unwrap().additions;
        assert_eq!(
            (lines("small.txt"), lines("blob.bin"), lines("data.csv")),
            (2, 0, 0)
        );
        let change = |p: &str| Change {
            path: p.into(),
            status: 'U',
            additions: 0,
            deletions: 0,
        };
        assert_eq!(
            file_diff(&wt, &rv.merge_base, &change("small.txt")),
            "+a\n+b"
        );
        assert_eq!(
            file_diff(&wt, &rv.merge_base, &change("blob.bin")),
            "Binary file"
        );
        assert_eq!(
            file_diff(&wt, &rv.merge_base, &change("data.csv")),
            "Too large to show"
        );
        // A tracked binary is said the same way.
        std::fs::write(wt.path.join("img.png"), [0_u8, 1, 2, 0xff]).unwrap();
        commit(&wt.path, "Add image").unwrap();
        std::fs::write(wt.path.join("img.png"), [0_u8, 9, 9, 0xff]).unwrap();
        let rv = review(&wt).unwrap();
        let tracked = Change {
            path: "img.png".into(),
            status: 'M',
            additions: 0,
            deletions: 0,
        };
        assert_eq!(file_diff(&wt, &rv.merge_base, &tracked), "Binary file");
    }

    #[test]
    fn a_pull_request_that_cant_be_opened_says_why() {
        let r = repo("pr-block");
        // No gh at all, whatever the origin.
        assert_eq!(pr_block_with(None, &r), Some(PrBlock::NoGh));
        let signed_in = fake_gh(&tmp(), "echo token", "echo token");
        let signed_out = fake_gh(
            &tmp(),
            "echo 'not logged in' >&2; exit 1",
            "echo no 1>&2\nexit /b 1",
        );
        // No origin, or one that isn't GitHub's.
        assert_eq!(
            pr_block_with(Some(&signed_in), &r),
            Some(PrBlock::NotGithub)
        );
        git(
            &r,
            &["remote", "add", "origin", "https://example.com/o/r.git"],
        )
        .unwrap();
        assert_eq!(
            pr_block_with(Some(&signed_in), &r),
            Some(PrBlock::NotGithub)
        );
        git(
            &r,
            &["remote", "set-url", "origin", "https://github.com/o/r.git"],
        )
        .unwrap();
        // A GitHub origin: only the login is left to check.
        assert_eq!(
            pr_block_with(Some(&signed_out), &r),
            Some(PrBlock::SignedOut)
        );
        assert_eq!(pr_block_with(Some(&signed_in), &r), None);
        for block in [PrBlock::NoGh, PrBlock::NotGithub, PrBlock::SignedOut] {
            assert!(!block.explain().contains('\n') && block.explain().ends_with('.'));
        }
    }
}
