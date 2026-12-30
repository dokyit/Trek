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
//! ([`landing`]); otherwise nothing there is touched, and it gets a worktree of its own. What it
//! writes over is kept beside the repository first (`before`): the folder ends with all of the
//! work in it, or as it was, even when Trek stops halfway. Whoever calls [`put_back`] says which,
//! once the thread is saved as back ([`settled`]) or isn't ([`undo`]).
//!
//! Git runs none of the repository's hooks here (`checkpoint`'s own way of calling it). Everything
//! blocks on git: run it off the main thread.

mod before;
mod index;
mod stays;
pub use before::{Undone, settled, undo};
pub use stays::{Made, made_since, refs_now};

use crate::checkpoint::{RESTORE_LIMIT, Repo, TempIndex};
use crate::worktree::{self, Worktree};
use anyhow::{Context as _, Result, bail};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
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

impl Work {
    /// What to move for its branch to move: never another one that's checked out by now.
    fn at(&self) -> String {
        let named = |b: &String| format!("refs/heads/{b}");
        self.branch.as_ref().map_or_else(|| "HEAD".into(), named)
    }
}

/// Work packed to go.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pack {
    pub work: Work,
    /// What was staged as it went, as a tree: [`landing`] looks whether that's still so.
    pub staged: Option<String>,
    /// What stays here, by path: new files that are too big or there to hold keys, changes git
    /// was told not to look at, repositories inside this one with work only they have, and
    /// staged versions unlike the file.
    pub stays: Vec<String>,
}

/// What a move would take, for the person to read first.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Preview {
    pub branch: Option<String>,
    /// Files changed since the last commit that would go.
    pub changed: usize,
    /// Commits no remote has, when there is a remote to compare with.
    pub unpushed: usize,
    /// Files in those commits that are there to hold keys or passwords: they go.
    pub keys: Vec<String>,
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
    let (mut tree, mut held) = repo.tree_into(&index, seed, secret)?;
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
    // Those go back as they came: what became of them here stays.
    if !held.is_empty() {
        let unlike = stays::unlike_the_files(repo, &index)?;
        repo.run(
            Some(&index),
            &["update-index", "--force-remove", "-z", "--stdin"],
            Some(&listed(held.iter().map(String::as_str))),
        )?;
        held.retain(|p| unlike.contains(p));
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
    stays.extend(held);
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
    Ok((tree, stays))
}

/// What of the work in `repo` isn't in `tree`, its files as [`files_now`] read them, which left
/// out `left` already.
fn staying(repo: &Repo, tree: &str, left: Vec<String>) -> Result<Vec<String>> {
    let mut stays = left;
    stays.extend(stays::hidden(repo)?);
    stays.extend(stays::inside(repo, tree)?);
    stays.extend(
        (stays::only_staged(repo)?.into_iter()).map(|p| format!("{p} (the staged version)")),
    );
    stays.sort();
    stays.dedup();
    Ok(stays)
}

/// What's staged in `repo`, as a tree.
fn staged(repo: &Repo) -> Result<String> {
    // From a copy: git writes what it worked out into the index it's given.
    let index = TempIndex::new();
    repo.copy_index(&index)?;
    repo.run(Some(&index), &["write-tree"], None)
}

/// A path two trees differ in.
struct Differs {
    path: String,
    /// What it is in each, as git writes it: `000000` where it isn't, `160000` for a repository.
    from: String,
    to: String,
    object_from: String,
    object_to: String,
}

impl Differs {
    fn new(&self) -> bool {
        self.from == "000000"
    }
    fn gone(&self) -> bool {
        self.to == "000000"
    }
    fn is_repository(&self) -> bool {
        self.from == "160000" || self.to == "160000"
    }
}

fn differs(repo: &Repo, from: &str, to: &str) -> Result<Vec<Differs>> {
    let out = repo.run_raw(
        None,
        &["diff-tree", "-r", "-z", "--no-renames", "--raw", from, to],
        None,
    )?;
    Ok(read_differs(&out))
}

/// `--raw -z`: ":<mode> <mode> <object> <object> <status>", then the path.
fn read_differs(out: &str) -> Vec<Differs> {
    let mut fields = out.split('\0').filter(|f| !f.is_empty());
    let mut all = vec![];
    while let (Some(meta), Some(path)) = (fields.next(), fields.next()) {
        let mut meta = meta.trim_start_matches(':').split(' ');
        if let (Some(from), Some(to), Some(object_from), Some(object_to)) =
            (meta.next(), meta.next(), meta.next(), meta.next())
        {
            all.push(Differs {
                path: path.to_string(),
                from: from.to_string(),
                to: to.to_string(),
                object_from: object_from.to_string(),
                object_to: object_to.to_string(),
            });
        }
    }
    all
}

/// `paths` as git reads them with `-z --stdin`.
fn listed<'a>(paths: impl IntoIterator<Item = &'a str>) -> Vec<u8> {
    paths
        .into_iter()
        .flat_map(|p| p.bytes().chain([0]))
        .collect()
}

/// What a move of the work in `dir` would take.
pub fn preview(dir: &Path) -> Result<Preview> {
    let repo = repo(dir).context("not a git repository")?;
    let (tree, left) = files_now(&repo, None)?;
    let stays = staying(&repo, &tree, left)?;
    let (unpushed, keys) = stays::unpushed(&repo)?;
    let changed = repo.run_raw(
        None,
        &["diff-tree", "-r", "--name-only", "-z", "HEAD", &tree],
        None,
    )?;
    Ok(Preview {
        branch: repo.branch(),
        changed: changed.split('\0').filter(|p| !p.is_empty()).count(),
        unpushed,
        keys,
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
    let (tree, left) = files_now(&repo, seed.as_deref())?;
    let stays = staying(&repo, &tree, left)?;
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
        staged: staged(&repo).ok(),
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
    repo.run(
        None,
        &[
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
/// the project. What was made is taken away again if it can't be finished. Returns what of `copy`
/// was left out ([`worktree::Copied::left_out`]).
pub fn check_out(
    project: &Path,
    wt: &Worktree,
    work: &Work,
    copy: &[String],
) -> Result<Vec<String>> {
    if !valid_commit(&work.head) || !valid_commit(&work.files) {
        bail!("not a move's work");
    }
    let main = repo(project).context("not a git repository")?;
    if let Some(parent) = wt.path.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("couldn't create {}", parent.display()))?;
    }
    let path = wt.path.to_string_lossy();
    main.run(None, &["worktree", "prune"], None)?;
    // Another's work is never moved, nor taken away because this went wrong.
    let branch = format!("refs/heads/{}", wt.branch);
    if main
        .run(None, &["rev-parse", "--verify", "-q", &branch], None)
        .is_ok()
    {
        bail!("there's a branch {} already", wt.branch);
    }
    if std::fs::symlink_metadata(&wt.path).is_ok() {
        bail!("there's something at {} already", wt.path.display());
    }
    let done = (|| {
        main.run(
            None,
            &["worktree", "add", "-q", "-b", &wt.branch, &path, &work.head],
            None,
        )?;
        let there = repo(&wt.path).context("the new worktree can't be opened")?;
        lay_out(&there, work)
    })();
    if let Err(e) = done {
        let _ = main.run(None, &["worktree", "remove", "--force", &path], None);
        let _ = main.run(None, &["worktree", "prune"], None);
        // Only where this put it.
        let _ = main.run(None, &["update-ref", "-d", &branch, &work.head], None);
        return Err(e);
    }
    Ok(worktree::copy_files(project, &wt.path, copy).left_out)
}

/// Put `work`'s uncommitted files in a new worktree that has its last commit checked out.
fn lay_out(there: &Repo, work: &Work) -> Result<()> {
    let differs = differs(there, &work.head, &work.files)?;
    // In a project that shows only some of its folders (a sparse checkout), what isn't committed
    // in the others would be nowhere to be seen, and gone with the next commit.
    let known: Vec<u8> = listed(
        (differs.iter())
            .filter(|d| !d.new())
            .map(|d| d.path.as_str()),
    );
    let show = || -> Result<()> {
        if !known.is_empty() {
            there.run(
                None,
                &["update-index", "--no-skip-worktree", "-z", "--stdin"],
                Some(&known),
            )?;
        }
        Ok(())
    };
    show()?;
    let all = "core.sparseCheckout=false";
    let args = ["-c", all, "read-tree", "-m", "-u", &work.head, &work.files];
    there.run(None, &args, None)?;
    there.run(None, &["reset", "-q"], None)?;
    show()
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

/// How the folder `dir` stands, `sent` having left it with `staged` in its index
/// ([`Pack::staged`]), and `back` coming. After [`undo`], when an earlier try was cut off.
pub fn landing(dir: &Path, sent: &Work, staged: Option<&str>, back: &Work) -> Result<Landing> {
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
    if head == back.head && tree == came {
        return Ok(Landing::Done);
    }
    if head != sent.head || !goes_on_from(&repo, &sent.head, &back.head) {
        return Ok(Landing::Changed);
    }
    // Staged since, or staged and nowhere else: moving the branch on would drop it.
    let now = self::staged(&repo).ok();
    if now.is_none()
        || staged.is_some_and(|s| Some(s) != now.as_deref())
        || !stays::only_staged(&repo)?.is_empty()
    {
        return Ok(Landing::Changed);
    }
    Ok(if tree == left {
        if in_the_way(&repo, &differs(&repo, &sent.files, &back.files)?)? {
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

/// Whether what comes would go over something here that never went: a file git ignores or that
/// stayed, one that stands where a folder comes in, or one git was told not to look at.
fn in_the_way(repo: &Repo, coming: &[Differs]) -> Result<bool> {
    let marked = stays::marked(repo)?;
    let gone: HashSet<&str> = (coming.iter().filter(|d| d.gone()))
        .map(|d| d.path.as_str())
        .collect();
    let there = |p: &Path| std::fs::symlink_metadata(repo.top.join(p));
    Ok(coming.iter().any(|d| {
        let path = Path::new(&d.path);
        marked.contains(&d.path)
            || d.new()
                && (there(path).is_ok()
                    || (path.ancestors().skip(1))
                        .filter(|a| !a.as_os_str().is_empty())
                        .any(|a| {
                            there(a).is_ok_and(|m| !m.is_dir())
                                && !gone.contains(a.to_string_lossy().as_ref())
                        }))
    }))
}

/// Put `back` (received already) into `dir`, which stands as `landing` says ([`Landing::Same`],
/// `Files` or `Done`): its files, its branch moved on to the last commit, and what wasn't
/// committed left uncommitted. If it can't be finished, `dir` is as it was before. When it is,
/// what was there is kept until [`settled`], and [`undo`] puts it back.
pub fn put_back(dir: &Path, id: &str, landing: Landing, sent: &Work, back: &Work) -> Result<()> {
    if !valid_id(id) {
        bail!("not a move's id");
    }
    match landing {
        Landing::Changed => bail!("the folder changed since the work left"),
        Landing::Done => return Ok(()),
        Landing::Same | Landing::Files => {}
    }
    let repo = repo(dir).context("not a git repository")?;
    let _one = before::one_at_a_time();
    // Until the folder is whole, nobody else's git stages, commits or checks out here.
    let lock = index::Lock::take(&repo, id)?;
    if !stays::only_staged(&repo)?.is_empty() {
        bail!("something was staged since the work left");
    }
    let coming = differs(&repo, &sent.files, &back.files)?;
    before::keep(&repo, id, &coming, sent, back)?;
    let done = (|| {
        if landing == Landing::Same {
            bring_in(&repo, &coming, sent, back)?;
        }
        if repo.branch() != sent.branch {
            bail!("another branch was checked out meanwhile");
        }
        // Only from the commit it left on: anything else moved it meanwhile.
        repo.run(
            None,
            &[
                "update-ref",
                "-m",
                "trek: back from another computer",
                &sent.at(),
                &back.head,
                &sent.head,
            ],
            None,
        )?;
        // The index still says what was staged on the old commit: left so, the next commit would
        // take the new ones back.
        index::unstage(&repo, &lock)
    })();
    let Err(e) = done else {
        return Ok(());
    };
    match before::roll_back(&repo, id, &lock) {
        Ok(Undone::AsItWas) => Err(e),
        Ok(Undone::TheirsNow) => Err(anyhow::anyhow!(
            "{e:#}. The folder was changed meanwhile, so it stays as it is"
        )),
        Err(left) => Err(anyhow::anyhow!("{e:#}. {left:#}")),
    }
}

/// Write the files `coming` changes. The user's index isn't touched.
fn bring_in(repo: &Repo, coming: &[Differs], sent: &Work, back: &Work) -> Result<()> {
    // Two names this computer takes for one: the second would go over the first.
    let mut names = HashSet::new();
    let written = coming.iter().filter(|d| !d.gone() && !d.is_repository());
    for d in written {
        if !names.insert(d.path.to_lowercase()) && same_file_by_case(repo) {
            bail!(
                "{} and another file there have the same name but for capital letters",
                d.path
            );
        }
    }
    // An index as the files are, so git sees nothing changed under it and takes away what `back`
    // hasn't.
    let index = TempIndex::new();
    repo.run(Some(&index), &["read-tree", &sent.files], None)?;
    let _ = repo.run(Some(&index), &["update-index", "-q", "--refresh"], None);
    // All of it, in a project that shows only some of its folders too.
    let all = "core.sparseCheckout=false";
    let args = ["-c", all, "read-tree", "-m", "-u", &sent.files, &back.files];
    repo.run(Some(&index), &args, None)?;
    Ok(())
}

/// Whether `A` and `a` are one file in this repository's folder, as git found when it was made.
fn same_file_by_case(repo: &Repo) -> bool {
    repo.run(None, &["config", "--bool", "core.ignoreCase"], None)
        .is_ok_and(|v| v == "true")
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
    use std::time::Duration;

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

    fn landing(dir: &Path, sent: &Work, back: &Work) -> Result<Landing> {
        super::landing(dir, sent, None, back)
    }

    fn put_back(dir: &Path, landing: Landing, sent: &Work, back: &Work) -> Result<()> {
        super::put_back(dir, ID, landing, sent, back)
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
    fn a_new_file_that_is_ignored_there_or_too_big_stays_as_it_was_here() {
        let t = Two::new();
        for path in ["notes.txt", "local/same.txt", "draft.txt", "grown.txt"] {
            write(&t.a, path, "from here\n");
        }
        let sent = t.go().work;
        let there = t.wt().path;
        write(&t.b, ".git/info/exclude", "notes.txt\nlocal/\ndraft.txt\n");
        write(&there, "notes.txt", "only for there\n");
        write(&there, "local/more.txt", "only for there\n");
        std::fs::remove_file(there.join("draft.txt")).unwrap();
        let big = vec![b'x'; crate::checkpoint::UNTRACKED_MAX as usize + 1];
        std::fs::write(there.join("grown.txt"), big).unwrap();
        write(&there, "dir/new.txt", "changed there\n");

        let bundle = t.root.join("back.bundle");
        let known = std::slice::from_ref(&sent.files);
        let pack = pack(&there, ID, Way::Back, known, &bundle).unwrap();
        assert_eq!(pack.stays, ["grown.txt", "notes.txt"]);
        let back = pack.work;
        let had = git(&there, &["ls-tree", "-r", "--name-only", &back.files]);
        assert!(!had.contains("more.txt"), "{had}");
        let blob = git(&there, &["show", &format!("{}:notes.txt", back.files)]);
        assert_eq!(blob, "from here", "what's in it now never leaves");
        receive(&t.a, ID, Way::Back, &bundle, &back).unwrap();
        let at = landing(&t.a, &sent, &back).unwrap();
        assert_eq!(at, Landing::Same);
        put_back(&t.a, at, &sent, &back).unwrap();
        for path in ["notes.txt", "local/same.txt", "grown.txt"] {
            assert_eq!(read(&t.a, path).as_deref(), Some("from here\n"), "{path}");
        }
        assert_eq!(read(&t.a, "draft.txt"), None, "deleted there");
        assert_eq!(
            read(&t.a, "dir/new.txt").as_deref(),
            Some("changed there\n")
        );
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

    fn feed(dir: &Path, args: &[&str], input: &str) -> String {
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
    }

    /// A commit on `parent` whose tree has `text` at `path`, however git feels about the path.
    fn crafted(dir: &Path, parent: &str, path: &[&str], text: &str) -> String {
        let mut object = feed(dir, &["hash-object", "-w", "--stdin"], text);
        let mut entry = "100755 blob";
        for part in path.iter().rev() {
            object = feed(dir, &["mktree"], &format!("{entry} {object}\t{part}\n"));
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

    /// Everything in `dir` but what git keeps for itself: each file with its bytes and what kind
    /// it is, each folder; the index with its marks; the commit and the branches.
    fn everything(dir: &Path) -> Vec<String> {
        let mut out = vec![];
        let mut dirs = vec![dir.to_path_buf()];
        while let Some(d) = dirs.pop() {
            for e in std::fs::read_dir(&d).unwrap().flatten() {
                let (at, kind) = (e.path(), e.file_type().unwrap());
                let name = at.strip_prefix(dir).unwrap().display().to_string();
                if name == ".git" {
                    continue;
                }
                if kind.is_dir() {
                    out.push(format!("{name}/"));
                    dirs.push(at);
                } else if kind.is_symlink() {
                    out.push(format!("{name} -> {:?}", std::fs::read_link(&at).unwrap()));
                } else {
                    let read_only = at.metadata().unwrap().permissions();
                    out.push(format!(
                        "{name} {read_only:?} {:?}",
                        std::fs::read(&at).unwrap()
                    ));
                }
            }
        }
        out.sort();
        out.push(git(dir, &["ls-files", "-s", "-v"]));
        out.push(git(dir, &["rev-parse", "HEAD"]));
        out.push(git(dir, &["for-each-ref", "refs/heads"]));
        out
    }

    /// A's folder has files a filter keeps elsewhere (as Git LFS does), and the filter stops
    /// working there.
    fn with_a_broken_filter() -> (Two, Work, Work) {
        let t = Two::new();
        for dir in [&t.a, &t.b] {
            git(dir, &["config", "filter.far.clean", "cat"]);
            git(dir, &["config", "filter.far.smudge", "cat"]);
            git(dir, &["config", "filter.far.required", "true"]);
        }
        write(&t.a, ".gitattributes", "*.far filter=far\n");
        write(&t.a, "m.far", "here\n");
        git(&t.a, &["add", ".gitattributes", "m.far"]);
        git(&t.a, &["commit", "-qm", "far"]);
        let sent = t.go().work;
        let there = t.wt().path;
        write(&there, "a/first.txt", "made there\n");
        write(&there, "changed.txt", "newer\n");
        std::fs::remove_file(there.join("dir/new.txt")).unwrap();
        write(&there, "m.far", "there\n");
        git(&there, &["add", "-A"]);
        git(&there, &["commit", "-qm", "there"]);
        write(&there, "z.txt", "last\n");
        let back = t.come(&sent);
        git(&t.a, &["config", "filter.far.smudge", "false"]);
        (t, sent, back)
    }

    #[test]
    fn a_return_that_fails_halfway_leaves_everything_as_it_was() {
        let (t, sent, back) = with_a_broken_filter();
        let before = everything(&t.a);
        let at = landing(&t.a, &sent, &back).unwrap();
        assert_eq!(at, Landing::Same);
        assert!(put_back(&t.a, at, &sent, &back).is_err());
        assert_eq!(everything(&t.a), before);
        // Working again, it comes back whole.
        git(&t.a, &["config", "filter.far.smudge", "cat"]);
        let at = landing(&t.a, &sent, &back).unwrap();
        assert_eq!(at, Landing::Same);
        put_back(&t.a, at, &sent, &back).unwrap();
        assert_eq!(read(&t.a, "m.far").as_deref(), Some("there\n"));
        assert_eq!(status(&t.a), status(&t.wt().path));
    }

    /// Until the thread is saved as back, the work can be taken out again: after a crash too.
    #[test]
    fn a_return_that_isnt_saved_is_taken_out_again() {
        let (t, sent, back) = with_a_broken_filter();
        git(&t.a, &["config", "filter.far.smudge", "cat"]);
        let before = everything(&t.a);
        let at = landing(&t.a, &sent, &back).unwrap();
        put_back(&t.a, at, &sent, &back).unwrap();
        assert_ne!(everything(&t.a), before);
        undo(&t.a, ID).unwrap();
        assert_eq!(everything(&t.a), before);
        undo(&t.a, ID).unwrap();
        // Somebody wrote in it meanwhile: that's kept beside it.
        let at = landing(&t.a, &sent, &back).unwrap();
        put_back(&t.a, at, &sent, &back).unwrap();
        write(&t.a, "changed.txt", "typed since\n");
        undo(&t.a, ID).unwrap();
        assert_eq!(read(&t.a, "changed.txt").as_deref(), Some("new\n"));
        assert_eq!(
            read(&t.a, "changed.txt.kept").as_deref(),
            Some("typed since\n")
        );
        std::fs::remove_file(t.a.join("changed.txt.kept")).unwrap();
        assert_eq!(everything(&t.a), before);
        // Saved, it stays.
        let at = landing(&t.a, &sent, &back).unwrap();
        put_back(&t.a, at, &sent, &back).unwrap();
        settled(&t.a, ID);
        let after = everything(&t.a);
        undo(&t.a, ID).unwrap();
        assert_eq!(everything(&t.a), after);
        assert!(!t.a.join(".git/trek-carry").exists());
    }

    /// The user's own git holds the index throughout: the new commits can't stay without it.
    #[test]
    fn an_index_that_stays_locked_takes_the_whole_return_back() {
        let t = Two::new();
        let sent = t.go().work;
        let there = t.wt().path;
        git(&there, &["add", "-A"]);
        git(&there, &["commit", "-qm", "there"]);
        write(&there, "kept.txt", "newer\n");
        let back = t.come(&sent);
        let before = everything(&t.a);
        write(&t.a, ".git/index.lock", "");
        let at = landing(&t.a, &sent, &back).unwrap();
        assert!(put_back(&t.a, at, &sent, &back).is_err());
        std::fs::remove_file(t.a.join(".git/index.lock")).unwrap();
        assert_eq!(everything(&t.a), before);
    }

    /// Something typed in a file while the work is being put in isn't lost with it.
    #[test]
    fn an_edit_made_while_a_return_fails_is_kept() {
        let t = Two::new();
        let sent = t.go().work;
        let there = t.wt().path;
        write(&there, "kept.txt", "newer\n");
        git(&there, &["add", "-A"]);
        git(&there, &["commit", "-qm", "there"]);
        let back = t.come(&sent);
        let before = everything(&t.a);
        let at = landing(&t.a, &sent, &back).unwrap();
        // The branch moves once the files are in, and something holds it.
        git(&t.a, &["config", "core.filesRefLockTimeout", "3000"]);
        write(&t.a, ".git/refs/heads/work.lock", "");
        std::thread::scope(|s| {
            let put = s.spawn(|| put_back(&t.a, at, &sent, &back));
            while read(&t.a, "kept.txt").as_deref() != Some("newer\n") {
                assert!(!put.is_finished(), "it didn't wait for the branch");
                std::thread::sleep(Duration::from_millis(20));
            }
            write(&t.a, "kept.txt", "typed meanwhile\n");
            assert!(put.join().unwrap().is_err());
        });
        std::fs::remove_file(t.a.join(".git/refs/heads/work.lock")).unwrap();
        git(&t.a, &["config", "--unset", "core.filesRefLockTimeout"]);
        assert_eq!(
            read(&t.a, "kept.txt.kept").as_deref(),
            Some("typed meanwhile\n")
        );
        std::fs::remove_file(t.a.join("kept.txt.kept")).unwrap();
        assert_eq!(everything(&t.a), before);
    }

    /// While the work goes in, nobody else's git changes the folder's index or its branch.
    #[test]
    fn git_waits_while_work_comes_back() {
        let t = Two::new();
        let sent = t.go().work;
        write(&t.wt().path, "kept.txt", "newer\n");
        let back = t.come(&sent);
        let at = landing(&t.a, &sent, &back).unwrap();
        // Staged and nowhere else, just before it goes in: the work waits outside.
        write(&t.a, "kept.txt", "staged here\n");
        git(&t.a, &["add", "kept.txt"]);
        write(&t.a, "kept.txt", "kept\n");
        let before = everything(&t.a);
        assert!(put_back(&t.a, at, &sent, &back).is_err());
        assert_eq!(everything(&t.a), before);
        assert_eq!(git(&t.a, &["show", ":kept.txt"]), "staged here");
        git(&t.a, &["reset", "-q", "kept.txt"]);

        write(&t.a, ".git/refs/heads/work.lock", "");
        git(&t.a, &["config", "core.filesRefLockTimeout", "3000"]);
        std::thread::scope(|s| {
            let put = s.spawn(|| put_back(&t.a, at, &sent, &back));
            while read(&t.a, "kept.txt").as_deref() != Some("newer\n") {
                assert!(!put.is_finished());
                std::thread::sleep(Duration::from_millis(20));
            }
            let out = Command::new("git")
                .args(["add", "kept.txt"])
                .current_dir(&t.a)
                .output()
                .unwrap();
            assert!(!out.status.success(), "it staged in a folder half done");
            std::fs::remove_file(t.a.join(".git/refs/heads/work.lock")).unwrap();
            put.join().unwrap().unwrap();
        });
        assert!(!t.a.join(".git/index.lock").exists());
        assert_eq!(status(&t.a), status(&t.wt().path));
    }

    /// What was staged after the work came in stays staged when it's taken out again.
    #[test]
    fn what_was_staged_since_a_return_stays_staged() {
        let t = Two::new();
        write(&t.a, "early.txt", "staged before\n");
        git(&t.a, &["add", "early.txt"]);
        let sent = t.go().work;
        let there = t.wt().path;
        git(&there, &["add", "-A"]);
        git(&there, &["commit", "-qm", "there"]);
        write(&there, "kept.txt", "newer\n");
        let back = t.come(&sent);
        let before = status(&t.a);
        let at = landing(&t.a, &sent, &back).unwrap();
        put_back(&t.a, at, &sent, &back).unwrap();
        write(&t.a, "since.txt", "only staged\n");
        git(&t.a, &["add", "since.txt"]);
        std::fs::remove_file(t.a.join("since.txt")).unwrap();
        git(&t.a, &["rm", "-q", "--cached", ".gitignore"]);
        // The lock another git holds is waited for, not gone over.
        write(&t.a, ".git/index.lock", "");
        assert!(undo(&t.a, ID).is_err());
        assert_eq!(git(&t.a, &["rev-parse", "HEAD"]), back.head);
        std::fs::remove_file(t.a.join(".git/index.lock")).unwrap();
        // One this move left when Trek stopped is taken over.
        write(&t.a, ".git/index.lock", &format!("trek-carry {ID}\n"));
        assert_eq!(undo(&t.a, ID).unwrap(), Undone::AsItWas);
        assert!(!t.a.join(".git/index.lock").exists());
        assert_eq!(git(&t.a, &["show", ":since.txt"]), "only staged");
        assert_eq!(git(&t.a, &["ls-files", ".gitignore"]), "");
        assert_eq!(git(&t.a, &["show", ":early.txt"]), "staged before");
        git(&t.a, &["reset", "-q", "--", "since.txt", ".gitignore"]);
        assert_eq!(status(&t.a), before);
    }

    /// Another branch at the very commit the work left on is somebody's own.
    #[test]
    fn work_on_another_branch_at_the_same_commit_isnt_taken_out() {
        let t = Two::new();
        let sent = t.go().work;
        write(&t.wt().path, "kept.txt", "newer\n");
        let back = t.come(&sent);
        assert_eq!(back.head, sent.head);
        let at = landing(&t.a, &sent, &back).unwrap();
        put_back(&t.a, at, &sent, &back).unwrap();
        git(&t.a, &["checkout", "-qb", "other"]);
        let now = everything(&t.a);
        assert_eq!(undo(&t.a, ID).unwrap(), Undone::TheirsNow);
        assert_eq!(everything(&t.a), now);
        assert_eq!(read(&t.a, "kept.txt").as_deref(), Some("newer\n"));
    }

    /// A link somebody changed or made since is kept, as a file is.
    #[cfg(unix)]
    #[test]
    fn a_link_changed_since_a_return_is_kept() {
        use std::os::unix::fs::symlink;
        let t = Two::new();
        symlink("old", t.a.join("link")).unwrap();
        git(&t.a, &["add", "link"]);
        git(&t.a, &["commit", "-qm", "a link"]);
        let sent = t.go().work;
        let there = t.wt().path;
        std::fs::remove_file(there.join("link")).unwrap();
        for (to, name) in [("new", "link"), ("new", "came"), ("new", "ours")] {
            symlink(to, there.join(name)).unwrap();
        }
        write(&there, "kept.txt", "newer\n");
        let back = t.come(&sent);
        let at = landing(&t.a, &sent, &back).unwrap();
        put_back(&t.a, at, &sent, &back).unwrap();
        for name in ["link", "came", "kept.txt"] {
            std::fs::remove_file(t.a.join(name)).unwrap();
            symlink(format!("mine-{name}"), t.a.join(name)).unwrap();
        }
        assert_eq!(undo(&t.a, ID).unwrap(), Undone::AsItWas);
        let to = |name: &str| std::fs::read_link(t.a.join(name)).ok();
        for name in ["link", "came", "kept.txt"] {
            let kept = to(&format!("{name}.kept"));
            assert_eq!(kept, Some(format!("mine-{name}").into()), "{name}");
        }
        assert_eq!(to("link"), Some("old".into()));
        assert_eq!((to("came"), to("ours")), (None, None));
        assert_eq!(to("ours.kept"), None, "it's only what came");
        assert_eq!(read(&t.a, "kept.txt").as_deref(), Some("kept\n"));
    }

    /// A tag with the branch's name changes nothing.
    #[test]
    fn a_tag_named_like_the_branch_is_no_other_branch() {
        let t = Two::new();
        git(&t.a, &["tag", "work"]);
        let sent = t.go().work;
        assert_eq!(sent.branch.as_deref(), Some("work"));
        let there = t.wt().path;
        git(&there, &["add", "-A"]);
        git(&there, &["commit", "-qm", "there"]);
        let back = t.come(&sent);
        let at = landing(&t.a, &sent, &back).unwrap();
        assert_eq!(at, Landing::Same);
        put_back(&t.a, at, &sent, &back).unwrap();
        assert_eq!(git(&t.a, &["rev-parse", "refs/heads/work"]), back.head);
        assert_eq!(git(&t.a, &["rev-parse", "refs/tags/work"]), sent.head);
    }

    /// What somebody committed on top of the work, or took to another branch, is theirs.
    #[test]
    fn work_built_on_since_isnt_taken_out() {
        for onto_a_branch in [false, true] {
            let t = Two::new();
            let sent = t.go().work;
            let there = t.wt().path;
            git(&there, &["add", "-A"]);
            git(&there, &["commit", "-qm", "there"]);
            let back = t.come(&sent);
            let at = landing(&t.a, &sent, &back).unwrap();
            put_back(&t.a, at, &sent, &back).unwrap();
            if onto_a_branch {
                git(&t.a, &["checkout", "-qb", "mine"]);
            } else {
                write(&t.a, "kept.txt", "mine\n");
                git(&t.a, &["commit", "-qam", "mine"]);
            }
            let theirs = everything(&t.a);
            assert_eq!(undo(&t.a, ID).unwrap(), Undone::TheirsNow);
            assert_eq!(everything(&t.a), theirs);
            // How it was is still kept, and another try leaves it alone too.
            assert!(t.a.join(".git/trek-carry").join(ID).exists());
            assert_eq!(landing(&t.a, &sent, &back).unwrap(), Landing::Changed);
        }
    }

    /// Git tells a change made in the second the index was written by the index's own time.
    #[test]
    fn a_change_made_as_the_index_was_written_still_shows() {
        let t = Two::new();
        git(&t.a, &["config", "core.trustctime", "false"]);
        let then = std::time::UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        let at_once = |path: &str| {
            let f = std::fs::File::options()
                .write(true)
                .open(t.a.join(path))
                .unwrap();
            f.set_modified(then).unwrap();
        };
        at_once("kept.txt");
        git(&t.a, &["add", "kept.txt"]);
        write(&t.a, "kept.txt", "KEPT\n");
        at_once("kept.txt");
        at_once(".git/index");
        let sent = t.go().work;
        write(&t.wt().path, "changed.txt", "newer\n");
        let back = t.come(&sent);
        at_once(".git/index");
        let at = landing(&t.a, &sent, &back).unwrap();
        assert_eq!(at, Landing::Same);
        put_back(&t.a, at, &sent, &back).unwrap();
        assert_eq!(undo(&t.a, ID).unwrap(), Undone::AsItWas);
        let index = t.a.join(".git/index").metadata().unwrap();
        assert_eq!(index.modified().unwrap(), then);
        assert_eq!(read(&t.a, "kept.txt").as_deref(), Some("KEPT\n"));
        assert!(status(&t.a).contains(" M kept.txt"), "{}", status(&t.a));
    }

    #[test]
    fn two_names_that_are_one_here_dont_come_in() {
        let t = Two::new();
        let sent = t.go().work;
        let there = t.wt().path;
        let tree = git(&there, &["write-tree"]);
        let object = git(&there, &["rev-parse", "HEAD:kept.txt"]);
        let listed = git(&there, &["ls-tree", &tree]);
        let mut both = listed.clone();
        for name in ["Notes.txt", "notes.txt"] {
            both.push_str(&format!("\n100644 blob {object}\t{name}"));
        }
        let tree = feed(&there, &["mktree"], &(both + "\n"));
        let head = git(&there, &["commit-tree", &tree, "-p", &sent.head, "-m", "x"]);
        git(&there, &["update-ref", &ref_name(ID, Way::Back), &head]);
        let bundle = t.root.join("names.bundle");
        let out = bundle.to_str().unwrap();
        let name = ref_name(ID, Way::Back);
        let not = format!("^{}", sent.files);
        git(&there, &["bundle", "create", "-q", out, &name, &not]);
        let back = Work {
            files: head,
            ..sent.clone()
        };
        receive(&t.a, ID, Way::Back, &bundle, &back).unwrap();
        git(&t.a, &["config", "core.ignoreCase", "true"]);
        let before = everything(&t.a);
        let at = landing(&t.a, &sent, &back).unwrap();
        assert_eq!(at, Landing::Same);
        let why = put_back(&t.a, at, &sent, &back).unwrap_err().to_string();
        assert!(why.contains("capital letters"), "{why}");
        assert_eq!(everything(&t.a), before);
    }

    /// A program there has a file open that it lets nobody replace.
    #[cfg(windows)]
    #[test]
    fn a_file_another_program_holds_takes_the_whole_return_back() {
        use std::os::windows::fs::OpenOptionsExt as _;
        let t = Two::new();
        let sent = t.go().work;
        for name in ["changed.txt", "kept.txt"] {
            write(&t.wt().path, name, "from there\n");
        }
        let back = t.come(&sent);
        let before = everything(&t.a);
        let at = landing(&t.a, &sent, &back).unwrap();
        assert_eq!(at, Landing::Same);
        // Others may read it, and neither write nor delete it.
        let held = (std::fs::File::options().read(true).share_mode(1))
            .open(t.a.join("kept.txt"))
            .unwrap();
        assert!(put_back(&t.a, at, &sent, &back).is_err());
        drop(held);
        undo(&t.a, ID).unwrap();
        assert_eq!(everything(&t.a), before);
        let at = landing(&t.a, &sent, &back).unwrap();
        put_back(&t.a, at, &sent, &back).unwrap();
        assert_eq!(read(&t.a, "kept.txt").as_deref(), Some("from there\n"));
    }

    /// Names other systems allow and Windows doesn't.
    #[cfg(windows)]
    #[test]
    fn a_name_windows_cant_write_leaves_everything_as_it_was() {
        for name in ["what?.txt", "aux.txt", "dot."] {
            let t = Two::new();
            let sent = t.go().work;
            let there = t.wt().path;
            let files = crafted(&there, &sent.head, &[name], "text\n");
            let of = ref_name(ID, Way::Back);
            git(&there, &["update-ref", &of, &files]);
            let bundle = t.root.join("name.bundle");
            let out = bundle.to_str().unwrap();
            let not = format!("^{}", sent.files);
            git(&there, &["bundle", "create", "-q", out, &of, &not]);
            let back = Work {
                files,
                ..sent.clone()
            };
            let before = everything(&t.a);
            if receive(&t.a, ID, Way::Back, &bundle, &back).is_ok()
                && let Ok(at) = landing(&t.a, &sent, &back)
                && at != Landing::Changed
            {
                assert!(put_back(&t.a, at, &sent, &back).is_err(), "{name}");
            }
            assert_eq!(everything(&t.a), before, "{name}");
        }
    }

    #[test]
    fn work_that_cant_be_laid_out_leaves_no_folder_and_no_branch() {
        let (t, _, back) = with_a_broken_filter();
        let before = everything(&t.a);
        let wt = t.wt_at("own");
        assert!(check_out(&t.a, &wt, &back, &[]).is_err());
        assert!(!wt.path.exists());
        assert_eq!(everything(&t.a), before);
    }

    #[test]
    fn a_file_where_a_folder_comes_in_is_left_alone() {
        let t = Two::new();
        write(&t.a, ".git/info/exclude", "secrets\n");
        write(&t.a, "secrets", "only here\n");
        let sent = t.go().work;
        write(&t.wt().path, "secrets/x.txt", "from there\n");
        let back = t.come(&sent);
        let before = everything(&t.a);
        assert_eq!(landing(&t.a, &sent, &back).unwrap(), Landing::Changed);
        assert_eq!(everything(&t.a), before);
    }

    #[test]
    fn what_is_only_staged_is_never_dropped() {
        // Staged and gone from the folder, and staged unlike the file.
        for gone in [true, false] {
            let t = Two::new();
            write(&t.a, "staged.txt", "only staged\n");
            git(&t.a, &["add", "staged.txt"]);
            match gone {
                true => std::fs::remove_file(t.a.join("staged.txt")).unwrap(),
                false => write(&t.a, "staged.txt", "on disk\n"),
            }
            let sent = t.go().work;
            write(&t.wt().path, "after.txt", "there\n");
            let back = t.come(&sent);
            let before = everything(&t.a);
            assert_eq!(landing(&t.a, &sent, &back).unwrap(), Landing::Changed);
            assert_eq!(everything(&t.a), before);
        }
    }

    #[test]
    fn what_was_staged_since_it_left_keeps_the_folder_as_it_is() {
        let t = Two::new();
        let pack = t.go();
        write(&t.wt().path, "after.txt", "there\n");
        let back = t.come(&pack.work);
        let staged = pack.staged.as_deref();
        let at = || super::landing(&t.a, &pack.work, staged, &back).unwrap();
        assert_eq!(at(), Landing::Same);
        git(&t.a, &["add", "changed.txt"]);
        assert_eq!(at(), Landing::Changed);
    }

    #[test]
    fn a_branch_and_a_stash_made_there_are_said_to_stay() {
        let t = Two::new();
        // The user's own from before, on that computer.
        write(&t.b, "kept.txt", "mine\n");
        git(&t.b, &["stash", "-q"]);
        git(&t.b, &["branch", "old"]);
        let sent = t.go().work;
        let there = t.wt().path;
        let before = refs_now(&there).unwrap();
        let made = |work: &Work| made_since(&there, &before, work).unwrap();
        assert_eq!(made(&sent), Made::default());
        git(&there, &["stash", "-q"]);
        git(&there, &["checkout", "-qb", "try-it"]);
        write(&there, "try.txt", "try\n");
        git(&there, &["add", "try.txt"]);
        git(&there, &["commit", "-qm", "try"]);
        // One with nothing of its own beside what comes back says nothing.
        git(&there, &["branch", "same", "trek/work"]);
        git(&there, &["checkout", "-q", "trek/work"]);
        let back = t.come(&sent);
        let want = Made {
            branches: vec!["try-it".into()],
            stashes: 1,
        };
        assert_eq!(made(&back), want);
    }

    #[test]
    fn commits_nobody_else_has_are_counted_with_the_keys_in_them() {
        let t = Two::new();
        // Without a remote nobody can say.
        assert_eq!(preview(&t.a).unwrap().unpushed, 0);
        git(&t.b, &["checkout", "-qb", "more"]);
        write(&t.b, "config/.env", "KEY=1\n");
        git(&t.b, &["add", "-f", "config/.env"]);
        git(&t.b, &["commit", "-qm", "one"]);
        write(&t.b, "x.txt", "x\n");
        git(&t.b, &["add", "x.txt"]);
        git(&t.b, &["commit", "-qm", "two"]);
        let seen = preview(&t.b).unwrap();
        assert_eq!(seen.unpushed, 2);
        assert_eq!(seen.keys, ["config/.env"]);
        // One that only a merge brought in, and not one that was pushed long ago.
        git(&t.b, &["checkout", "-qb", "side", "HEAD~1"]);
        write(&t.b, "y.txt", "y\n");
        git(&t.b, &["add", "y.txt"]);
        git(&t.b, &["commit", "-qm", "side"]);
        git(&t.b, &["merge", "-q", "--no-commit", "--no-ff", "more"]);
        write(&t.b, "merged/.env", "KEY=2\n");
        git(&t.b, &["add", "-f", "merged/.env"]);
        git(&t.b, &["commit", "-qm", "merged"]);
        let seen = preview(&t.b).unwrap();
        assert_eq!(seen.keys, ["config/.env", "merged/.env"]);
    }

    /// A file git was told not to look at that was deleted: that stays too, and is said.
    #[test]
    fn a_marked_file_that_was_deleted_is_said_to_stay() {
        let t = Two::new();
        git(&t.a, &["update-index", "--assume-unchanged", "kept.txt"]);
        git(&t.a, &["update-index", "--skip-worktree", "commit.txt"]);
        for gone in ["kept.txt", "commit.txt"] {
            std::fs::remove_file(t.a.join(gone)).unwrap();
        }
        // Git may leave the second out of the folder by itself.
        assert_eq!(preview(&t.a).unwrap().stays, ["kept.txt"]);
    }

    #[test]
    fn a_mark_on_a_file_stays() {
        let t = Two::new();
        write(&t.a, "local.txt", "shared\n");
        git(&t.a, &["add", "local.txt"]);
        git(&t.a, &["commit", "-qm", "local"]);
        git(&t.a, &["update-index", "--assume-unchanged", "local.txt"]);
        write(&t.a, "local.txt", "mine\n");
        let pack = t.go();
        assert!(pack.stays.contains(&"local.txt".to_string()), "{pack:?}");
        write(&t.wt().path, "after.txt", "there\n");
        let back = t.come(&pack.work);
        let at = landing(&t.a, &pack.work, &back).unwrap();
        assert_eq!(at, Landing::Same);
        put_back(&t.a, at, &pack.work, &back).unwrap();
        assert_eq!(read(&t.a, "local.txt").as_deref(), Some("mine\n"));
        assert!(git(&t.a, &["ls-files", "-v"]).contains("h local.txt"));
        // Changed there too, it's not written over.
        write(&t.wt().path, "local.txt", "theirs\n");
        let before = everything(&t.a);
        let sent = Work { ..back };
        let back = t.come(&sent);
        assert_eq!(landing(&t.a, &sent, &back).unwrap(), Landing::Changed);
        assert_eq!(everything(&t.a), before);
    }

    #[test]
    fn commits_only_a_repository_inside_has_are_said_to_stay() {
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
        assert_eq!(preview(&t.a).unwrap().stays, Vec::<String>::new());
        // A commit nobody else has, in the submodule, and its place in the project committed.
        write(&t.a, "lib/lib.txt", "mine\n");
        git(&t.a.join("lib"), &["commit", "-qam", "only here"]);
        git(&t.a, &["commit", "-qam", "newer lib"]);
        // And a repository that's simply in a folder.
        let nested = t.a.join("nested");
        std::fs::create_dir_all(&nested).unwrap();
        git(&nested, &["init", "-q"]);
        write(&nested, "n.txt", "n\n");
        git(&nested, &["add", "-A"]);
        git(&nested, &["commit", "-qm", "n"]);
        assert_eq!(preview(&t.a).unwrap().stays, ["lib", "nested"]);
        assert_eq!(t.go().stays, ["lib", "nested"]);
    }

    #[test]
    fn a_change_outside_a_sparse_checkout_isnt_lost() {
        let t = Two::new();
        write(&t.a, "out/b.txt", "b\n");
        write(&t.a, "out/gone.txt", "g\n");
        write(&t.a, "in/a.txt", "a\n");
        git(&t.a, &["add", "-A"]);
        git(&t.a, &["commit", "-qm", "folders"]);
        write(&t.a, "out/b.txt", "changed\n");
        write(&t.a, "out/new.txt", "new\n");
        std::fs::remove_file(t.a.join("out/gone.txt")).unwrap();
        git(&t.b, &["sparse-checkout", "set", "in"]);
        let sent = t.go().work;
        let there = t.wt().path;
        assert_eq!(read(&there, "out/b.txt").as_deref(), Some("changed\n"));
        assert_eq!(status(&there), status(&t.a));
        let back = t.come(&sent);
        assert_eq!(landing(&t.a, &sent, &back).unwrap(), Landing::Done);
    }

    /// A project can keep its hooks among its files.
    #[cfg(unix)]
    #[test]
    fn hooks_among_the_files_arent_run() {
        use std::os::unix::fs::PermissionsExt as _;
        let hook = |dir: &Path, ran: &Path| {
            for name in [
                "reference-transaction",
                "post-index-change",
                "post-checkout",
            ] {
                let at = format!(".hooks/{name}");
                write(dir, &at, &format!("#!/bin/sh\ntouch '{}'\n", ran.display()));
                let run = std::fs::Permissions::from_mode(0o755);
                std::fs::set_permissions(dir.join(at), run).unwrap();
            }
        };
        let t = Two::new();
        let (out, home) = (t.root.join("ran-there"), t.root.join("ran-here"));
        // Out: A's hooks, with the project there keeping its hooks in that folder.
        hook(&t.a, &out);
        git(&t.b, &["config", "core.hooksPath", ".hooks"]);
        let sent = t.go().work;
        let there = crate::checkpoint::Repo::find(&t.wt().path).unwrap();
        there.snapshot("t", "1").unwrap();
        assert!(!out.exists());
        // Back: hooks made there, and the same setting here.
        hook(&t.wt().path, &home);
        git(&t.b, &["config", "--unset", "core.hooksPath"]);
        let back = t.come(&sent);
        git(&t.a, &["config", "core.hooksPath", ".hooks"]);
        for f in std::fs::read_dir(t.a.join(".hooks")).unwrap().flatten() {
            assert!(
                !std::fs::read_to_string(f.path())
                    .unwrap()
                    .contains("ran-here")
            );
        }
        let at = landing(&t.a, &sent, &back).unwrap();
        put_back(&t.a, at, &sent, &back).unwrap();
        forget(&t.a, ID).unwrap();
        let here = crate::checkpoint::Repo::find(&t.a).unwrap();
        here.snapshot("t", "1").unwrap();
        pack(
            &t.a,
            ID,
            Way::Out,
            &[sent.head.clone()],
            &t.root.join("x.bundle"),
        )
        .unwrap();
        forget(&t.a, ID).unwrap();
        assert!(!home.exists() && !out.exists());
        // git by itself does run them, so this test can tell.
        git(&t.a, &["update-ref", "refs/x", "HEAD"]);
        assert!(home.exists());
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
