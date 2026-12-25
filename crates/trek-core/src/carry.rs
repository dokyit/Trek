//! A thread's work carried to another of the user's computers, and back: its commits and its
//! uncommitted files in one git bundle, so nothing is pushed anywhere on the way.
//!
//! What goes is a commit of the working tree as it is ([`crate::checkpoint`] makes it, through an
//! index of its own) hung on the branch's last commit. The other computer reads it into a private
//! ref, checks the last commit out in a worktree of its own, and lays the files over it, so what
//! was uncommitted is uncommitted there too. Both computers keep what was sent under
//! `refs/trek/carry/<move>/out`: the way back sends only what's new since.
//!
//! What git ignores stays where it is, and so do new files that hold keys or passwords by their
//! name, and new files over `checkpoint::UNTRACKED_MAX`: [`Pack::stays`] names those. What was
//! staged is uncommitted on the other side, no longer staged.
//!
//! The way back goes into the folder it left only while that folder is exactly as it was
//! ([`landing`]); otherwise nothing there is touched, and it gets a worktree of its own.
//!
//! Git runs with the repository's hooks off here: some projects keep them among their files, and
//! checking out another computer's files would run them. Everything blocks on git: run it off the
//! main thread.

use crate::checkpoint::{RESTORE_LIMIT, Repo, TempIndex};
use crate::worktree::{self, Worktree};
use anyhow::{Context as _, Result, bail};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

const ROOT: &str = "refs/trek/carry";

/// The most commits the other computer is asked about, to find what it has already.
pub const ASKED: usize = 256;

/// Which way work goes: out to the other computer, or back from it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Way {
    Out,
    Back,
}

/// Where the work of move `id` going `way` is kept.
pub fn ref_name(id: &str, way: Way) -> String {
    let way = match way {
        Way::Out => "out",
        Way::Back => "back",
    };
    format!("{ROOT}/{id}/{way}")
}

/// Whether `id` may name a move in a ref: a UUID as Trek writes one, whatever another computer
/// sends.
pub fn valid_id(id: &str) -> bool {
    id.len() == 36
        && id
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b) || b == b'-')
}

/// Whether `s` is a commit's full name (SHA-1 or SHA-256), and so no option or revision
/// expression of git's.
pub fn valid_commit(s: &str) -> bool {
    matches!(s.len(), 40 | 64)
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// A folder's work at one moment: its last commit, and its files as they are.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Work {
    /// The last commit.
    pub head: String,
    /// A commit of the files as they are, on `head`.
    pub files: String,
    /// The branch checked out (`None`: a detached HEAD).
    #[serde(default)]
    pub branch: Option<String>,
}

/// Work packed to go.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pack {
    pub work: Work,
    /// New files that stay here: too big, or there to hold keys or passwords.
    pub stays: Vec<String>,
}

/// What a move would take, for the person to read first.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Preview {
    pub branch: Option<String>,
    /// Files changed since the last commit that would go.
    pub changed: usize,
    pub stays: Vec<String>,
}

/// Why the work in a folder can't go now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Blocked {
    NotGit,
    NoCommit,
    /// A merge, rebase, cherry-pick or revert is halfway: what git keeps of it beside the files
    /// wouldn't go along.
    Halfway,
}

/// The working tree `dir` is in, given long enough to read it.
fn repo(dir: &Path) -> Option<Repo> {
    Repo::find(dir).map(|r| r.with_limit(RESTORE_LIMIT))
}

fn no_hooks(repo: &Repo) -> Result<String> {
    let common = repo.run(
        None,
        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
        None,
    )?;
    // A folder that isn't there has no hooks in it.
    Ok(format!("core.hooksPath={common}/trek-no-hooks"))
}

/// Why the work in `dir` can't go, if it can't.
pub fn blocked(dir: &Path) -> Option<Blocked> {
    let Some(repo) = repo(dir) else {
        return Some(Blocked::NotGit);
    };
    if head(&repo).is_err() {
        return Some(Blocked::NoCommit);
    }
    let halfway = [
        "MERGE_HEAD",
        "CHERRY_PICK_HEAD",
        "REVERT_HEAD",
        "rebase-merge",
        "rebase-apply",
        "sequencer",
    ]
    .iter()
    .any(|name| {
        repo.run(
            None,
            &["rev-parse", "--path-format=absolute", "--git-path", name],
            None,
        )
        .is_ok_and(|p| Path::new(&p).exists())
    });
    let unmerged = repo
        .run(None, &["ls-files", "--unmerged"], None)
        .is_ok_and(|out| !out.is_empty());
    (halfway || unmerged).then_some(Blocked::Halfway)
}

fn head(repo: &Repo) -> Result<String> {
    repo.run(
        None,
        &["rev-parse", "--verify", "-q", "HEAD^{commit}"],
        None,
    )
}

/// The files in `repo` as they are, without what stays, and what does. `seed`: the work that came
/// here, which says what kind of file each new one was where it came from.
fn files_now(repo: &Repo, seed: Option<&str>) -> Result<(String, Vec<String>)> {
    let secret = crate::bots::muse_control::is_secret_file;
    let index = TempIndex::new();
    let mut tree = repo.tree_into(&index, seed, secret)?;
    // Added to the index already, and in no commit yet: as new as an untracked one.
    let staged = repo.run_raw(
        Some(&index),
        &[
            "diff-index",
            "--cached",
            "--no-renames",
            "--diff-filter=A",
            "--name-only",
            "-z",
            "HEAD",
        ],
        None,
    )?;
    let new: Vec<&str> = staged
        .split('\0')
        .filter(|p| !p.is_empty() && secret(p))
        .collect();
    if !new.is_empty() {
        let list = new.join("\0") + "\0";
        repo.run(
            Some(&index),
            &["update-index", "--force-remove", "-z", "--stdin"],
            Some(list.as_bytes()),
        )?;
        tree = repo.run(Some(&index), &["write-tree"], None)?;
    }
    // What git couldn't read is still changed against the index it was to go into: the work
    // isn't whole without it.
    let differs = |more: &[&str]| -> Result<Vec<String>> {
        let args = [&["diff-files", "--name-only", "-z"], more].concat();
        let out = repo.run_raw(Some(&index), &args, None)?;
        let paths = out.split('\0').filter(|p| !p.is_empty());
        Ok(paths.map(str::to_string).collect())
    };
    let unread = differs(&["--ignore-submodules=dirty"])?;
    if let Some(path) = unread.iter().find(|p| !new.contains(&p.as_str())) {
        bail!("git couldn't read {path}");
    }
    // What isn't committed inside a submodule is another repository's.
    let mut stays = differs(&[])?;
    stays.retain(|p| !unread.contains(p));
    let left = repo.run_raw(
        Some(&index),
        &["ls-files", "-z", "--others", "--exclude-standard"],
        None,
    )?;
    stays.extend(
        (left.split('\0'))
            .filter(|p| !p.is_empty())
            .map(str::to_string),
    );
    stays.sort();
    stays.dedup();
    Ok((tree, stays))
}

/// What a move of the work in `dir` would take.
pub fn preview(dir: &Path) -> Result<Preview> {
    let repo = repo(dir).context("not a git repository")?;
    let (tree, stays) = files_now(&repo, None)?;
    let changed = repo.run_raw(
        None,
        &["diff-tree", "-r", "--name-only", "-z", "HEAD", &tree],
        None,
    )?;
    Ok(Preview {
        branch: repo.branch(),
        changed: changed.split('\0').filter(|p| !p.is_empty()).count(),
        stays,
    })
}

/// Commits of `dir`'s to ask the other computer about, newest first: where the branch left what
/// was pushed, the latest ones, then ever fewer of the older ones.
pub fn ask_about(dir: &Path) -> Result<Vec<String>> {
    let repo = repo(dir).context("not a git repository")?;
    let mut out: Vec<String> = vec![];
    let pushed = repo
        .run(
            None,
            &[
                "rev-list",
                "--boundary",
                "--max-count=2000",
                "HEAD",
                "--not",
                "--remotes",
            ],
            None,
        )
        .unwrap_or_default();
    out.extend(
        pushed
            .lines()
            .filter_map(|l| l.strip_prefix('-'))
            .take(32)
            .map(str::to_string),
    );
    let all = repo.run(None, &["rev-list", "HEAD"], None)?;
    let all: Vec<&str> = all.lines().collect();
    let (mut at, mut step) = (0, 1);
    while at < all.len() && out.len() < ASKED - 1 {
        out.push(all[at].to_string());
        if at >= 128 {
            step *= 2;
        }
        at += step;
    }
    // The first commit of all says whether it's the same repository, at least.
    out.extend(all.last().map(|c| c.to_string()));
    let mut seen = std::collections::HashSet::new();
    out.retain(|c| seen.insert(c.clone()));
    Ok(out)
}

/// Which of `asked` the repository at `dir` has whole: on a branch, a tag or a remote's branch,
/// so everything before each is here too.
pub fn known(dir: &Path, asked: &[String]) -> Result<Vec<String>> {
    let repo = repo(dir).context("not a git repository")?;
    let asked: Vec<&str> = asked
        .iter()
        .filter(|c| valid_commit(c))
        .take(ASKED)
        .map(String::as_str)
        .collect();
    if asked.is_empty() {
        return Ok(vec![]);
    }
    let input = asked.join("\n") + "\n";
    let there = repo.run(
        None,
        &["cat-file", "--batch-check=%(objectname) %(objecttype)"],
        Some(input.as_bytes()),
    )?;
    let there: Vec<&str> = there
        .lines()
        .filter_map(|l| l.strip_suffix(" commit"))
        .collect();
    if there.is_empty() {
        return Ok(vec![]);
    }
    // Those no ref leads to are only left over: git may drop them, or what came before them.
    // As arguments: git before 2.42 takes no options from its input.
    let mut args = vec!["rev-list"];
    args.extend(&there);
    args.extend(["--not", "--all"]);
    let loose = repo.run(None, &args, None)?;
    let loose: std::collections::HashSet<&str> = loose.lines().collect();
    Ok(there
        .into_iter()
        .filter(|c| !loose.contains(c))
        .map(str::to_string)
        .collect())
}

/// Pack the work in `dir` into the bundle `into`, leaving out what the other computer has
/// (`known`), and keep it here as move `id`'s, going `way`. Nothing else in the repository
/// changes.
pub fn pack(dir: &Path, id: &str, way: Way, known: &[String], into: &Path) -> Result<Pack> {
    if !valid_id(id) {
        bail!("not a move's id");
    }
    let repo = repo(dir).context("not a git repository")?;
    let known: Vec<&String> = known.iter().filter(|c| valid_commit(c)).take(64).collect();
    if known.is_empty() {
        bail!("the other computer has none of this branch's history");
    }
    let head = head(&repo)?;
    let seed = (way == Way::Back).then(|| ref_name(id, Way::Out));
    let (tree, stays) = files_now(&repo, seed.as_deref())?;
    let files = repo.commit(&tree)?;
    // The files are of the commit read above: a commit made meanwhile would leave them on another.
    if repo.run(None, &["rev-parse", &format!("{files}^")], None)? != head {
        bail!("the branch moved on while it was being read");
    }
    let name = ref_name(id, way);
    repo.run(None, &["update-ref", &name, &files], None)?;
    let into = into.to_string_lossy();
    // Git compares files with each other for shared parts, which for large ones (pictures,
    // recordings) takes minutes and finds nothing: those go as they are.
    let large = "core.bigFileThreshold=1m";
    let mut args = vec!["-c", large, "bundle", "create", "-q", &into, name.as_str()];
    let not: Vec<String> = known.iter().map(|c| format!("^{c}")).collect();
    args.extend(not.iter().map(String::as_str));
    repo.run(None, &args, None)?;
    Ok(Pack {
        work: Work {
            head,
            files,
            branch: repo.branch(),
        },
        stays,
    })
}

/// Read `bundle` into the repository at `dir` as move `id`'s work going `way`, checking that it's
/// the work that was announced. Only that private ref changes. Names git won't check out (`.git/…`)
/// are refused when it's checked out: git looks at every path then, not as it reads a bundle.
pub fn receive(dir: &Path, id: &str, way: Way, bundle: &Path, work: &Work) -> Result<()> {
    if !valid_id(id) || !valid_commit(&work.head) || !valid_commit(&work.files) {
        bail!("not a move's work");
    }
    let repo = repo(dir).context("not a git repository")?;
    let name = ref_name(id, way);
    let bundle = bundle.to_string_lossy();
    let hooks = no_hooks(&repo)?;
    repo.run(
        None,
        &[
            "-c",
            &hooks,
            "-c",
            "gc.auto=0",
            "-c",
            "maintenance.auto=false",
            "fetch",
            "-q",
            "--no-tags",
            "--no-write-fetch-head",
            "--no-recurse-submodules",
            &bundle,
            &format!("+{name}:{name}"),
        ],
        None,
    )?;
    let got = repo.run(None, &["rev-parse", &name], None)?;
    let on = repo.run(None, &["rev-parse", &format!("{name}^")], None);
    if got != work.files || on.ok().as_deref() != Some(work.head.as_str()) {
        let _ = repo.run(None, &["update-ref", "-d", &name], None);
        bail!("what came isn't the work that was announced");
    }
    Ok(())
}

/// Check `work` (received already) out in `wt`, a new worktree of `project`'s on a new branch,
/// with its uncommitted files uncommitted, and `copy` the ignored files a new worktree gets from
/// the project. What was made is taken away again if it can't be finished.
pub fn check_out(project: &Path, wt: &Worktree, work: &Work, copy: &[String]) -> Result<()> {
    if !valid_commit(&work.head) || !valid_commit(&work.files) {
        bail!("not a move's work");
    }
    let main = repo(project).context("not a git repository")?;
    let hooks = no_hooks(&main)?;
    if let Some(parent) = wt.path.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("couldn't create {}", parent.display()))?;
    }
    let path = wt.path.to_string_lossy();
    main.run(None, &["worktree", "prune"], None)?;
    // `-b` refuses a branch that's there: another's work is never moved.
    let made = main.run(
        None,
        &[
            "-c", &hooks, "worktree", "add", "-q", "-b", &wt.branch, &path, &work.head,
        ],
        None,
    );
    // Nothing was made: whatever is at that path is another thread's.
    made?;
    let done = (|| {
        let there = repo(&wt.path).context("the new worktree can't be opened")?;
        there.run(
            None,
            &[
                "-c",
                &hooks,
                "read-tree",
                "-m",
                "-u",
                &work.head,
                &work.files,
            ],
            None,
        )?;
        there.run(None, &["-c", &hooks, "reset", "-q"], None)
    })();
    if let Err(e) = done {
        let _ = main.run(None, &["worktree", "remove", "--force", &path], None);
        let _ = main.run(None, &["branch", "-D", "-q", &wt.branch], None);
        return Err(e);
    }
    worktree::copy_files(project, &wt.path, copy);
    Ok(())
}

/// Where work that comes back lands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Landing {
    /// The folder is exactly as it was left.
    Same,
    /// Its files are in place already, and its branch isn't moved yet: Trek stopped halfway.
    Files,
    /// It's all in place already.
    Done,
    /// The folder changed, or is gone: nothing there is to be touched.
    Changed,
}

/// How the folder `dir` stands, `sent` having left it and `back` coming.
pub fn landing(dir: &Path, sent: &Work, back: &Work) -> Result<Landing> {
    let Some(repo) = repo(dir) else {
        return Ok(Landing::Changed);
    };
    if blocked(dir).is_some() || repo.branch() != sent.branch {
        return Ok(Landing::Changed);
    }
    let head = head(&repo)?;
    // One that can't be read whole isn't known to be as it was left.
    let Ok((tree, _)) = files_now(&repo, None) else {
        return Ok(Landing::Changed);
    };
    let (left, came) = (repo.tree_of(&sent.files)?, repo.tree_of(&back.files)?);
    Ok(if head == back.head && tree == came {
        Landing::Done
    } else if head != sent.head || !goes_on_from(&repo, &sent.head, &back.head) {
        Landing::Changed
    } else if tree == left {
        if in_the_way(&repo, sent, back)? {
            Landing::Changed
        } else {
            Landing::Same
        }
    } else if tree == came {
        Landing::Files
    } else {
        Landing::Changed
    })
}

/// Whether `to` has `from` in its history. Commits rewritten there (amended, rebased) don't move a
/// branch here.
fn goes_on_from(repo: &Repo, from: &str, to: &str) -> bool {
    repo.run(None, &["merge-base", "--is-ancestor", from, to], None)
        .is_ok()
}

/// Whether a file that's new in `back` would go over one that's here and never went (one git
/// ignores, or one that stayed).
fn in_the_way(repo: &Repo, sent: &Work, back: &Work) -> Result<bool> {
    let new = repo.run_raw(
        None,
        &[
            "diff-tree",
            "-r",
            "--no-renames",
            "--diff-filter=A",
            "--name-only",
            "-z",
            &sent.files,
            &back.files,
        ],
        None,
    )?;
    Ok(new
        .split('\0')
        .filter(|p| !p.is_empty())
        .any(|p| std::fs::symlink_metadata(repo.top.join(p)).is_ok()))
}

/// Put `back` (received already) into `dir`, which stands as `landing` says ([`Landing::Same`],
/// `Files` or `Done`): its files, its branch moved on to the last commit, and what wasn't
/// committed left uncommitted. It ends as it began if it can't be finished.
pub fn put_back(dir: &Path, landing: Landing, sent: &Work, back: &Work) -> Result<()> {
    let repo = repo(dir).context("not a git repository")?;
    let hooks = no_hooks(&repo)?;
    let turn = |from: &str, to: &str| -> Result<()> {
        // The index as the files are, so git sees nothing changed under it and takes away what
        // `to` hasn't.
        repo.run(None, &["-c", &hooks, "read-tree", from], None)?;
        let _ = repo.run(
            None,
            &["-c", &hooks, "update-index", "-q", "--refresh"],
            None,
        );
        repo.run(
            None,
            &["-c", &hooks, "read-tree", "-m", "-u", from, to],
            None,
        )?;
        Ok(())
    };
    match landing {
        Landing::Changed => bail!("the folder changed since the work left"),
        Landing::Done => {}
        Landing::Same | Landing::Files => {
            // The user's own index comes back if this can't be finished: what was staged is in it.
            let index = std::fs::read(repo.index_file()).ok();
            let restore = || {
                if let Some(bytes) = &index {
                    let _ = std::fs::write(repo.index_file(), bytes);
                }
            };
            if landing == Landing::Same
                && let Err(e) = turn(&sent.files, &back.files)
            {
                restore();
                return Err(e);
            }
            // Only from the commit it left on: anything else moved it meanwhile.
            let moved = repo.run(
                None,
                &[
                    "-c",
                    &hooks,
                    "update-ref",
                    "-m",
                    "trek: back from another computer",
                    "HEAD",
                    &back.head,
                    &sent.head,
                ],
                None,
            );
            if let Err(e) = moved {
                if turn(&back.files, &sent.files).is_ok() {
                    restore();
                }
                return Err(e);
            }
        }
    }
    repo.run(None, &["-c", &hooks, "reset", "-q"], None)?;
    Ok(())
}

/// Forget move `id`'s work in the repository at `dir`: its refs, not what they came to.
pub fn forget(dir: &Path, id: &str) -> Result<()> {
    if !valid_id(id) {
        return Ok(());
    }
    let Some(repo) = repo(dir) else {
        return Ok(());
    };
    for way in [Way::Out, Way::Back] {
        let name = ref_name(id, way);
        if repo
            .run(None, &["rev-parse", "--verify", "-q", &name], None)
            .is_ok()
        {
            repo.run(None, &["update-ref", "-d", &name], None)?;
        }
    }
    Ok(())
}

/// A folder for bundles on their way, this user's alone.
pub fn bundles_dir() -> PathBuf {
    crate::paths::data_dir().join("carry")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;
    use std::sync::atomic::{AtomicU64, Ordering};

    const ID: &str = "0b9d4c1e-5a51-4a0e-9d86-0c7f1a2b3c4d";

    /// Two computers' clones of one repository, `a` with work of its own.
    struct Two {
        root: PathBuf,
        a: PathBuf,
        b: PathBuf,
    }

    impl Drop for Two {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    fn git(dir: &Path, args: &[&str]) -> String {
        let out = Command::new("git")
            .args([
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@example.com",
                "-c",
                "commit.gpgSign=false",
            ])
            .args(args)
            .current_dir(dir)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }

    fn write(dir: &Path, path: &str, text: &str) {
        let p = dir.join(path);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    fn read(dir: &Path, path: &str) -> Option<String> {
        std::fs::read_to_string(dir.join(path)).ok()
    }

    fn status(dir: &Path) -> String {
        let out = Command::new("git")
            .args(["status", "--porcelain", "-uall"])
            .current_dir(dir)
            .output()
            .unwrap();
        String::from_utf8_lossy(&out.stdout).into_owned()
    }

    impl Two {
        fn new() -> Two {
            static N: AtomicU64 = AtomicU64::new(0);
            let root = std::env::temp_dir().join(format!(
                "trek-carry-test-{}-{}",
                std::process::id(),
                N.fetch_add(1, Ordering::Relaxed)
            ));
            let _ = std::fs::remove_dir_all(&root);
            std::fs::create_dir_all(&root).unwrap();
            let (a, b) = (root.join("a"), root.join("b"));
            std::fs::create_dir_all(&a).unwrap();
            git(&a, &["init", "-q", "-b", "main"]);
            git(&a, &["config", "core.autocrlf", "false"]);
            write(&a, "kept.txt", "kept\n");
            write(&a, "changed.txt", "old\n");
            write(&a, "gone.txt", "gone\n");
            write(&a, ".gitignore", "*.log\n.env\n");
            git(&a, &["add", "-A"]);
            git(&a, &["commit", "-qm", "first"]);
            // Set as it's cloned: Windows' git would check the files out with other line ends.
            let (from, to) = (a.to_str().unwrap(), b.to_str().unwrap());
            git(
                &root,
                &["clone", "-q", "-c", "core.autocrlf=false", from, to],
            );
            // A's own work: a commit nobody else has, and files not committed.
            git(&a, &["checkout", "-qb", "work"]);
            write(&a, "commit.txt", "committed\n");
            git(&a, &["add", "-A"]);
            git(&a, &["commit", "-qm", "on the laptop"]);
            write(&a, "changed.txt", "new\n");
            std::fs::remove_file(a.join("gone.txt")).unwrap();
            write(&a, "dir/new.txt", "brand new\n");
            write(&a, "debug.log", "noise\n");
            Two { root, a, b }
        }

        fn wt(&self) -> Worktree {
            Worktree {
                path: self.root.join("wt"),
                branch: "trek/work".into(),
                base: "main".into(),
            }
        }

        fn wt_at(&self, name: &str) -> Worktree {
            Worktree {
                path: self.root.join(name),
                branch: format!("trek/{name}"),
                base: "main".into(),
            }
        }

        /// A's work, on B.
        fn go(&self) -> Pack {
            let known = known(&self.b, &ask_about(&self.a).unwrap()).unwrap();
            let bundle = self.root.join("out.bundle");
            let pack = pack(&self.a, ID, Way::Out, &known, &bundle).unwrap();
            receive(&self.b, ID, Way::Out, &bundle, &pack.work).unwrap();
            check_out(&self.b, &self.wt(), &pack.work, &[]).unwrap();
            pack
        }

        /// B's work, received on A (and not put anywhere yet).
        fn come(&self, sent: &Work) -> Work {
            let bundle = self.root.join("back.bundle");
            let back = pack(
                &self.wt().path,
                ID,
                Way::Back,
                std::slice::from_ref(&sent.files),
                &bundle,
            )
            .unwrap();
            receive(&self.a, ID, Way::Back, &bundle, &back.work).unwrap();
            back.work
        }
    }

    #[test]
    fn work_arrives_as_it_was_and_leaves_the_folder_alone() {
        let t = Two::new();
        let before = (status(&t.a), git(&t.a, &["rev-parse", "HEAD"]));
        let pack = t.go();
        assert_eq!(pack.work.branch.as_deref(), Some("work"));
        assert_eq!(pack.stays, Vec::<String>::new());
        let there = t.wt().path;
        assert_eq!(status(&there), status(&t.a), "uncommitted there too");
        assert_eq!(read(&there, "commit.txt").as_deref(), Some("committed\n"));
        assert_eq!(read(&there, "changed.txt").as_deref(), Some("new\n"));
        assert_eq!(read(&there, "dir/new.txt").as_deref(), Some("brand new\n"));
        assert_eq!(read(&there, "debug.log"), None, "ignored files stay");
        assert_eq!(git(&there, &["rev-parse", "HEAD"]), before.1);
        assert_eq!((status(&t.a), git(&t.a, &["rev-parse", "HEAD"])), before);
        // B's own checkout and branches are as they were, but for the new one.
        assert_eq!(status(&t.b), "");
        assert_eq!(git(&t.b, &["branch", "--show-current"]), "main");
    }

    #[test]
    fn work_comes_back_into_the_folder_it_left() {
        let t = Two::new();
        let sent = t.go().work;
        let there = t.wt().path;
        git(&there, &["add", "-A"]);
        git(&there, &["commit", "-qm", "on the other one"]);
        write(&there, "after.txt", "not committed\n");
        std::fs::remove_file(there.join("dir/new.txt")).unwrap();
        let back = t.come(&sent);
        let at = landing(&t.a, &sent, &back).unwrap();
        assert_eq!(at, Landing::Same);
        put_back(&t.a, at, &sent, &back).unwrap();
        assert_eq!(status(&t.a), status(&there));
        assert_eq!(
            git(&t.a, &["log", "--format=%s", "-2"]),
            "on the other one\non the laptop"
        );
        assert_eq!(git(&t.a, &["branch", "--show-current"]), "work");
        assert_eq!(read(&t.a, "dir/new.txt"), None);
        assert_eq!(read(&t.a, "debug.log").as_deref(), Some("noise\n"));
        // Asked again (the word that it's done was lost): nothing more to do.
        assert_eq!(landing(&t.a, &sent, &back).unwrap(), Landing::Done);
        put_back(&t.a, Landing::Done, &sent, &back).unwrap();
        assert_eq!(status(&t.a), status(&there));
    }

    #[test]
    fn a_folder_changed_meanwhile_is_left_alone() {
        let t = Two::new();
        let sent = t.go().work;
        write(&t.wt().path, "after.txt", "there\n");
        let back = t.come(&sent);
        // An edit, a commit, another branch, a file in the way that git ignores.
        write(&t.a, "kept.txt", "edited here\n");
        assert_eq!(landing(&t.a, &sent, &back).unwrap(), Landing::Changed);
        write(&t.a, "kept.txt", "kept\n");
        assert_eq!(landing(&t.a, &sent, &back).unwrap(), Landing::Same);
        git(&t.a, &["checkout", "-qb", "elsewhere"]);
        assert_eq!(landing(&t.a, &sent, &back).unwrap(), Landing::Changed);
        git(&t.a, &["checkout", "-q", "work"]);
        git(&t.a, &["commit", "-qam", "here"]);
        assert_eq!(landing(&t.a, &sent, &back).unwrap(), Landing::Changed);
        assert!(put_back(&t.a, Landing::Changed, &sent, &back).is_err());
        // It gets a worktree of its own instead, with everything in it.
        let wt = Worktree {
            path: t.root.join("back"),
            branch: "trek/back".into(),
            base: "work".into(),
        };
        check_out(&t.a, &wt, &back, &[]).unwrap();
        assert_eq!(read(&wt.path, "after.txt").as_deref(), Some("there\n"));
        assert_eq!(status(&wt.path), status(&t.wt().path));
        assert_eq!(
            landing(&t.root.join("nowhere"), &sent, &back).unwrap(),
            Landing::Changed
        );
    }

    #[test]
    fn a_new_file_never_goes_over_one_that_stayed() {
        let t = Two::new();
        write(&t.a, ".env", "mine\n");
        let sent = t.go().work;
        let there = t.wt().path;
        write(&there, ".env", "theirs\n");
        git(&there, &["add", "-f", ".env"]);
        git(&there, &["commit", "-qm", "env"]);
        let back = t.come(&sent);
        assert_eq!(landing(&t.a, &sent, &back).unwrap(), Landing::Changed);
        assert_eq!(read(&t.a, ".env").as_deref(), Some("mine\n"));
    }

    #[test]
    fn stopped_between_the_files_and_the_branch_it_finishes() {
        let t = Two::new();
        let sent = t.go().work;
        let there = t.wt().path;
        git(&there, &["add", "-A"]);
        git(&there, &["commit", "-qm", "there"]);
        write(&there, "kept.txt", "changed there\n");
        let back = t.come(&sent);
        write(&t.a, "kept.txt", "changed there\n");
        assert_eq!(landing(&t.a, &sent, &back).unwrap(), Landing::Files);
        put_back(&t.a, Landing::Files, &sent, &back).unwrap();
        assert_eq!(status(&t.a), " M kept.txt\n");
        assert_eq!(git(&t.a, &["log", "--format=%s", "-1"]), "there");
    }

    #[test]
    fn keys_and_big_files_stay_and_are_named() {
        let t = Two::new();
        write(&t.a, "deploy.pem", "key\n");
        write(&t.a, "config/.env.local", "KEY=1\n");
        git(&t.a, &["add", "config/.env.local"]);
        std::fs::write(
            t.a.join("movie.mov"),
            vec![0u8; crate::checkpoint::UNTRACKED_MAX as usize + 1],
        )
        .unwrap();
        let stays = ["config/.env.local", "deploy.pem", "movie.mov"];
        let seen = preview(&t.a).unwrap();
        assert_eq!(seen.stays, stays);
        assert_eq!((seen.changed, seen.branch.as_deref()), (3, Some("work")));
        let before = status(&t.a);
        let pack = t.go();
        assert_eq!(pack.stays, stays);
        for path in stays {
            assert!(!t.wt().path.join(path).exists(), "{path}");
        }
        assert_eq!(status(&t.a), before, "still staged here");
        // They're no reason to call the folder changed, and they're there after.
        write(&t.wt().path, "after.txt", "there\n");
        let back = t.come(&pack.work);
        let at = landing(&t.a, &pack.work, &back).unwrap();
        assert_eq!(at, Landing::Same);
        put_back(&t.a, at, &pack.work, &back).unwrap();
        assert_eq!(read(&t.a, "config/.env.local").as_deref(), Some("KEY=1\n"));
        assert_eq!(read(&t.a, "deploy.pem").as_deref(), Some("key\n"));
    }

    #[test]
    fn another_repository_shares_no_history() {
        let t = Two::new();
        let other = t.root.join("other");
        std::fs::create_dir_all(&other).unwrap();
        git(&other, &["init", "-q", "-b", "main"]);
        write(&other, "x", "x\n");
        git(&other, &["add", "-A"]);
        git(&other, &["commit", "-qm", "unrelated"]);
        let asked = ask_about(&t.a).unwrap();
        assert_eq!(known(&other, &asked).unwrap(), Vec::<String>::new());
        assert!(pack(&t.a, ID, Way::Out, &[], &t.root.join("x.bundle")).is_err());
        // What another computer sends is a commit's name or nothing.
        assert_eq!(
            known(&t.b, &["--all".into(), "HEAD".into()]).unwrap(),
            Vec::<String>::new()
        );
    }

    #[test]
    fn a_commit_no_branch_leads_to_isnt_counted_on() {
        let t = Two::new();
        git(&t.b, &["checkout", "-q", "--detach"]);
        write(&t.b, "loose.txt", "loose\n");
        git(&t.b, &["add", "-A"]);
        git(&t.b, &["commit", "-qm", "loose"]);
        let loose = git(&t.b, &["rev-parse", "HEAD"]);
        git(&t.b, &["checkout", "-q", "main"]);
        let main = git(&t.b, &["rev-parse", "HEAD"]);
        assert_eq!(known(&t.b, &[loose, main.clone()]).unwrap(), [main]);
    }

    #[test]
    fn work_that_isnt_what_was_announced_is_refused() {
        let t = Two::new();
        let known = known(&t.b, &ask_about(&t.a).unwrap()).unwrap();
        let bundle = t.root.join("out.bundle");
        let pack = pack(&t.a, ID, Way::Out, &known, &bundle).unwrap();
        let other = Work {
            head: git(&t.a, &["rev-parse", "main"]),
            ..pack.work.clone()
        };
        assert!(receive(&t.b, ID, Way::Out, &bundle, &other).is_err());
        assert_eq!(git(&t.b, &["for-each-ref", "refs/trek"]), "");
        assert!(receive(&t.b, "../../heads/main", Way::Out, &bundle, &pack.work).is_err());
        std::fs::write(&bundle, "not a bundle").unwrap();
        assert!(receive(&t.b, ID, Way::Out, &bundle, &pack.work).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn hooks_kept_among_the_files_dont_run() {
        use std::os::unix::fs::PermissionsExt as _;
        let t = Two::new();
        let ran = t.root.join("ran");
        write(
            &t.a,
            ".hooks/post-checkout",
            &format!("#!/bin/sh\ntouch '{}'\n", ran.display()),
        );
        std::fs::set_permissions(
            t.a.join(".hooks/post-checkout"),
            std::fs::Permissions::from_mode(0o755),
        )
        .unwrap();
        git(&t.a, &["add", "-A"]);
        git(&t.a, &["commit", "-qm", "hooks"]);
        let there = t.wt().path;
        let hooks = there.join(".hooks");
        git(&t.b, &["config", "core.hooksPath", hooks.to_str().unwrap()]);
        t.go();
        assert!(hooks.join("post-checkout").exists());
        assert!(!ran.exists());
        // git's own checkout there does run it, so this test can tell.
        git(&there, &["checkout", "-q", "--detach"]);
        assert!(ran.exists());
    }

    /// A commit on `parent` whose tree has `text` at `path`, however git feels about the path.
    fn crafted(dir: &Path, parent: &str, path: &[&str], text: &str) -> String {
        let feed = |args: &[&str], input: &str| {
            use std::io::Write as _;
            let mut child = Command::new("git")
                .args(args)
                .current_dir(dir)
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::piped())
                .spawn()
                .unwrap();
            let mut stdin = child.stdin.take().unwrap();
            stdin.write_all(input.as_bytes()).unwrap();
            drop(stdin);
            let out = child.wait_with_output().unwrap();
            assert!(out.status.success(), "git {args:?}");
            String::from_utf8_lossy(&out.stdout).trim().to_string()
        };
        let mut object = feed(&["hash-object", "-w", "--stdin"], text);
        let mut entry = "100755 blob";
        for part in path.iter().rev() {
            object = feed(&["mktree"], &format!("{entry} {object}\t{part}\n"));
            entry = "040000 tree";
        }
        git(
            dir,
            &["commit-tree", &object, "-p", parent, "-m", "crafted"],
        )
    }

    #[test]
    fn paths_into_git_itself_are_refused() {
        let t = Two::new();
        let sent = t.go().work;
        let bundle = t.root.join("bad.bundle");
        let there = t.wt().path;
        let bad = crafted(
            &there,
            &sent.head,
            &[".git", "hooks", "post-checkout"],
            "#!/bin/sh\n",
        );
        let name = ref_name(ID, Way::Back);
        git(&there, &["update-ref", &name, &bad]);
        git(
            &there,
            &[
                "bundle",
                "create",
                "-q",
                bundle.to_str().unwrap(),
                &name,
                &format!("^{}", sent.files),
            ],
        );
        let back = Work {
            files: bad,
            ..sent.clone()
        };
        let before = status(&t.a);
        // Whether it's stopped as it's read or as it's laid out, nothing is written.
        if receive(&t.a, ID, Way::Back, &bundle, &back).is_ok() {
            let at = landing(&t.a, &sent, &back);
            assert!(!matches!(at, Ok(at) if put_back(&t.a, at, &sent, &back).is_ok()));
            assert!(check_out(&t.a, &t.wt_at("bad"), &back, &[]).is_err());
        }
        assert!(!t.root.join("bad").exists());
        assert!(!t.a.join(".git/hooks/post-checkout").exists());
        assert_eq!(status(&t.a), before);
    }

    #[test]
    fn commits_rewritten_there_dont_move_the_branch_here() {
        let t = Two::new();
        let sent = t.go().work;
        git(&t.wt().path, &["commit", "-qa", "--amend", "-m", "amended"]);
        let back = t.come(&sent);
        assert_eq!(landing(&t.a, &sent, &back).unwrap(), Landing::Changed);
    }

    /// Windows keeps neither which files run nor links: a new one goes back as it came.
    #[cfg(unix)]
    #[test]
    fn a_new_file_keeps_its_kind_through_a_computer_that_cant_tell() {
        use std::os::unix::fs::PermissionsExt as _;
        let t = Two::new();
        write(&t.a, "run.sh", "#!/bin/sh\n");
        let run = std::fs::Permissions::from_mode(0o755);
        std::fs::set_permissions(t.a.join("run.sh"), run).unwrap();
        std::os::unix::fs::symlink("kept.txt", t.a.join("link")).unwrap();
        git(&t.b, &["config", "core.fileMode", "false"]);
        git(&t.b, &["config", "core.symlinks", "false"]);
        let sent = t.go().work;
        let there = t.wt().path;
        assert!(there.join("link").symlink_metadata().unwrap().is_file());
        let plain = std::fs::Permissions::from_mode(0o644);
        std::fs::set_permissions(there.join("run.sh"), plain).unwrap();
        write(&there, "run.sh", "#!/bin/sh\necho hi\n");
        let back = t.come(&sent);
        let at = landing(&t.a, &sent, &back).unwrap();
        assert_eq!(at, Landing::Same);
        put_back(&t.a, at, &sent, &back).unwrap();
        let mode = t.a.join("run.sh").metadata().unwrap().permissions().mode();
        assert_eq!(mode & 0o111, 0o111);
        assert!(t.a.join("link").symlink_metadata().unwrap().is_symlink());
        assert_eq!(
            read(&t.a, "run.sh").as_deref(),
            Some("#!/bin/sh\necho hi\n")
        );
    }

    #[test]
    fn a_merge_halfway_waits() {
        let t = Two::new();
        assert_eq!(blocked(&t.a), None);
        git(&t.a, &["commit", "-qam", "mine"]);
        git(&t.a, &["checkout", "-qb", "other", "main"]);
        write(&t.a, "changed.txt", "theirs\n");
        git(&t.a, &["commit", "-qam", "theirs"]);
        let merge = Command::new("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
            .args(["merge", "-q", "work"])
            .current_dir(&t.a)
            .output()
            .unwrap();
        assert!(!merge.status.success(), "it conflicts");
        assert_eq!(blocked(&t.a), Some(Blocked::Halfway));
        assert_eq!(blocked(&t.root), Some(Blocked::NotGit));
    }

    #[test]
    fn a_branch_that_exists_is_never_taken() {
        let t = Two::new();
        git(&t.b, &["branch", "trek/work"]);
        let at = git(&t.b, &["rev-parse", "trek/work"]);
        let known = known(&t.b, &ask_about(&t.a).unwrap()).unwrap();
        let bundle = t.root.join("out.bundle");
        let pack = pack(&t.a, ID, Way::Out, &known, &bundle).unwrap();
        receive(&t.b, ID, Way::Out, &bundle, &pack.work).unwrap();
        assert!(check_out(&t.b, &t.wt(), &pack.work, &[]).is_err());
        assert_eq!(git(&t.b, &["rev-parse", "trek/work"]), at);
    }

    #[test]
    fn work_that_cant_be_checked_out_leaves_another_threads_folder_alone() {
        let t = Two::new();
        let sent = t.go().work;
        write(&t.wt().path, "mine.txt", "somebody's\n");
        // The same name again: that folder and branch are the first thread's.
        assert!(check_out(&t.b, &t.wt(), &sent, &[]).is_err());
        assert_eq!(
            read(&t.wt().path, "mine.txt").as_deref(),
            Some("somebody's\n")
        );
        assert!(!git(&t.b, &["branch", "--list", "trek/work"]).is_empty());
    }

    #[test]
    fn changes_inside_a_submodule_stay_and_dont_stop_the_rest() {
        let t = Two::new();
        let module = t.root.join("module");
        std::fs::create_dir_all(&module).unwrap();
        git(&module, &["init", "-q", "-b", "main"]);
        write(&module, "lib.txt", "lib\n");
        git(&module, &["add", "-A"]);
        git(&module, &["commit", "-qm", "lib"]);
        let from = module.to_str().unwrap();
        let add = ["-c", "protocol.file.allow=always", "submodule", "add", "-q"];
        git(&t.a, &[&add[..], &[from, "lib"]].concat());
        git(&t.a, &["commit", "-qm", "with lib"]);
        write(&t.a, "lib/lib.txt", "changed inside\n");
        assert_eq!(preview(&t.a).unwrap().stays, ["lib"]);
        let sent = t.go().work;
        write(&t.wt().path, "kept.txt", "from there\n");
        let back = t.come(&sent);
        let landing = landing(&t.a, &sent, &back).unwrap();
        assert_eq!(landing, Landing::Same);
        put_back(&t.a, landing, &sent, &back).unwrap();
        assert_eq!(read(&t.a, "kept.txt").as_deref(), Some("from there\n"));
        assert_eq!(
            read(&t.a, "lib/lib.txt").as_deref(),
            Some("changed inside\n")
        );
    }

    #[test]
    fn forgetting_a_move_takes_only_its_refs() {
        let t = Two::new();
        let sent = t.go().work;
        t.come(&sent);
        forget(&t.a, ID).unwrap();
        forget(&t.b, ID).unwrap();
        assert_eq!(git(&t.a, &["for-each-ref", "refs/trek"]), "");
        assert_eq!(git(&t.b, &["for-each-ref", "refs/trek"]), "");
        assert!(t.wt().path.join("commit.txt").exists());
        forget(&t.a, ID).unwrap();
    }
}
