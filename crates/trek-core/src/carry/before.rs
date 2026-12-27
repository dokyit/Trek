//! A folder as it was before work came back into it. Whatever goes wrong while git writes (a
//! filter that fails, a full disk, a file another program holds, Trek or the computer stopping),
//! the folder is put back from here: every file with the bytes it had, the branch, and the index.
//!
//! It's kept in the repository's own folder (`.git/trek-carry/<move>`), so the files can be linked
//! rather than copied. `before.json` says what's in it, and counts: with it there, the folder is
//! to be put back; without it, the rest is only left over.

use super::{Differs, Work, differs, head, index, repo, valid_id};
use crate::checkpoint::Repo;
use crate::durable;
use anyhow::{Context as _, Result, bail};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

const LIST: &str = "before.json";
const INDEX: &str = "index";

#[derive(Serialize, Deserialize)]
struct Before {
    sent: Work,
    back: Work,
    index: bool,
    paths: Vec<Was>,
}

/// What was at a path.
#[derive(Serialize, Deserialize)]
struct Was {
    path: String,
    #[serde(flatten)]
    what: What,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "was", rename_all = "snake_case")]
enum What {
    /// A file, kept under this number.
    File {
        n: usize,
    },
    Link,
    Folder,
    /// Nothing. `within`: how many of the folders on the way to it were there.
    Nothing {
        within: usize,
    },
}

/// How a folder is after [`undo`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Undone {
    /// As it was before the work came back, if it ever did.
    AsItWas,
    /// Somebody committed on that work, or put it on another branch: it's left as they have it,
    /// and what it was stays kept.
    TheirsNow,
}

/// Work comes back into one folder at a time, and is taken out again the same way.
pub(super) fn one_at_a_time() -> MutexGuard<'static, ()> {
    static ONE: Mutex<()> = Mutex::new(());
    ONE.lock().unwrap_or_else(|e| e.into_inner())
}

fn folder(repo: &Repo, id: &str) -> Result<PathBuf> {
    let git = repo.index_file().parent().context("no git folder")?;
    Ok(git.join("trek-carry").join(id))
}

/// Keep what `coming` would change in `repo`.
pub(super) fn keep(
    repo: &Repo,
    id: &str,
    coming: &[Differs],
    sent: &Work,
    back: &Work,
) -> Result<()> {
    let kept = folder(repo, id)?;
    if kept.join(LIST).exists() {
        bail!("an earlier try is still to be taken out of the folder");
    }
    let _ = std::fs::remove_dir_all(&kept);
    let made = (|| {
        std::fs::create_dir_all(&kept)?;
        let has_index = repo.index_file().exists();
        if has_index {
            index::copy(repo.index_file(), &kept.join(INDEX))?;
        }
        let mut paths = vec![];
        for (n, d) in coming.iter().enumerate() {
            let at = repo.top.join(&d.path);
            let what = match std::fs::symlink_metadata(&at) {
                Ok(m) if m.is_symlink() => What::Link,
                Ok(m) if m.is_dir() => What::Folder,
                Ok(_) => {
                    // The same file under another name: git writes a new one in its place.
                    let to = kept.join(n.to_string());
                    if std::fs::hard_link(&at, &to).is_err() {
                        durable::copy(&at, &to)
                            .with_context(|| format!("couldn't keep {}", d.path))?;
                    }
                    What::File { n }
                }
                Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => {
                    let ways: Vec<&Path> = Path::new(&d.path).ancestors().skip(1).collect();
                    let is_dir = |a: &&&Path| {
                        std::fs::symlink_metadata(repo.top.join(a)).is_ok_and(|m| m.is_dir())
                    };
                    What::Nothing {
                        within: ways.iter().filter(is_dir).count(),
                    }
                }
                Err(e) => return Err(e).with_context(|| format!("couldn't read {}", d.path)),
            };
            paths.push(Was {
                path: d.path.clone(),
                what,
            });
        }
        let list = serde_json::to_vec(&Before {
            sent: sent.clone(),
            back: back.clone(),
            index: has_index,
            paths,
        })?;
        // Whole on the disk before the first file is touched.
        let new = kept.join("before.new");
        let mut f = std::fs::File::create(&new)?;
        std::io::Write::write_all(&mut f, &list)?;
        f.sync_all()?;
        drop(f);
        durable::rename(&new, &kept.join(LIST))?;
        for above in kept.ancestors().skip(1).take(2) {
            durable::folder(above)?;
        }
        anyhow::Ok(())
    })();
    if made.is_err() {
        let _ = std::fs::remove_dir_all(&kept);
    }
    made.context("couldn't keep the folder as it is first")
}

/// The thread is saved as back: what was in `dir` before goes.
pub fn settled(dir: &Path, id: &str) {
    if let Some(kept) = (repo(dir).filter(|_| valid_id(id))).and_then(|r| folder(&r, id).ok()) {
        let _one = one_at_a_time();
        forget(&kept);
    }
}

fn forget(kept: &Path) {
    let _ = std::fs::remove_file(kept.join(LIST));
    let _ = std::fs::remove_dir_all(kept);
    // Gone with the last one in it.
    let _ = kept.parent().map(std::fs::remove_dir);
}

/// Take move `id`'s work out of `dir` again, if it went in and that isn't [`settled`]: every file,
/// the branch and the index are as they were. Nothing to undo is no error.
pub fn undo(dir: &Path, id: &str) -> Result<Undone> {
    let Some(repo) = repo(dir).filter(|_| valid_id(id)) else {
        return Ok(Undone::AsItWas);
    };
    let _one = one_at_a_time();
    if folder(&repo, id)?.join(LIST).exists() {
        let lock = index::Lock::take(&repo, id)?;
        return roll_back(&repo, id, &lock);
    }
    // It never went in, or is as it was already: Trek stopped just before, or just after.
    index::Lock::clear(&repo, id);
    forget(&folder(&repo, id)?);
    Ok(Undone::AsItWas)
}

/// Somebody may have worked in the folder meanwhile: a file that's neither what went nor what came
/// is set aside beside its old name.
pub(super) fn roll_back(repo: &Repo, id: &str, lock: &index::Lock) -> Result<Undone> {
    let kept = folder(repo, id)?;
    let list = match std::fs::read(kept.join(LIST)) {
        Ok(l) => l,
        Err(e) if e.kind() == ErrorKind::NotFound => {
            forget(&kept);
            return Ok(Undone::AsItWas);
        }
        Err(e) => return Err(e).context("couldn't read what the folder was"),
    };
    let was: Before = serde_json::from_slice(&list).context("couldn't read what the folder was")?;
    let now = head(repo)?;
    let on_it = now == was.sent.head || now == was.back.head;
    if !on_it || repo.branch() != was.sent.branch {
        return Ok(Undone::TheirsNow);
    }
    let since = match was.index {
        true => index::staged_since(repo, &kept.join(INDEX), &was.back.head)?,
        false => String::new(),
    };
    let mut failed: Vec<String> = vec![];
    if now != was.sent.head {
        repo.run(
            None,
            &[
                "update-ref",
                "-m",
                "trek: as it was",
                &was.sent.at(),
                &was.sent.head,
                &was.back.head,
            ],
            None,
        )?;
    }
    let known = known(repo, &was)?;
    let ours = |path: &str| known.get(path).copied().unwrap_or(false);
    let mut say = |path: &str, e: std::io::Error| failed.push(format!("{path} ({e})"));
    // Removals first: a new file may stand where a folder goes, and the other way round.
    for w in &was.paths {
        let What::Nothing { within } = w.what else {
            continue;
        };
        let at = repo.top.join(&w.path);
        match clear(&at, || ours(&w.path)) {
            Ok(()) => prune(&repo.top, Path::new(&w.path), within),
            Err(e) => say(&w.path, e),
        }
    }
    let mut links = vec![];
    for w in &was.paths {
        let at = repo.top.join(&w.path);
        let done = match w.what {
            What::Nothing { .. } => continue,
            What::Link => {
                links.push(w.path.as_str());
                match ours(&w.path) {
                    true => Ok(()),
                    false => clear(&at, || false),
                }
            }
            What::Folder => std::fs::create_dir_all(&at),
            What::File { n } => put(&kept.join(n.to_string()), &at, || ours(&w.path)),
        };
        if let Err(e) = done {
            say(&w.path, e);
        }
    }
    if let Err(e) = repo.restore_paths(&was.sent.files, &links).map(|bad| {
        failed.extend(bad.into_iter().map(|(p, why)| format!("{p} ({why})")));
    }) {
        failed.push(format!("{e:#}"));
    }
    if was.index
        && let Err(e) = index::put_back(repo, &kept.join(INDEX), &since, lock)
    {
        failed.push(format!("the index ({e:#})"));
    }
    if let Some(first) = failed.first() {
        // Kept, for another try.
        let more = match failed.len() {
            1 => String::new(),
            n => format!(" and {} more", n - 1),
        };
        bail!("The folder isn't as it was yet: couldn't put back {first}{more}");
    }
    forget(&kept);
    Ok(Undone::AsItWas)
}

/// Which files and links there now are as one of the two computers had them in the move.
fn known(repo: &Repo, was: &Before) -> Result<HashMap<String, bool>> {
    let all = differs(repo, &was.sent.files, &was.back.files)?;
    let kind = |d: &Differs| std::fs::symlink_metadata(repo.top.join(&d.path));
    let links: Vec<(String, bool)> = (all.iter())
        .filter(|d| kind(d).is_ok_and(|m| m.is_symlink()))
        .map(|d| {
            let to = std::fs::read_link(repo.top.join(&d.path)).ok();
            let args = ["hash-object", "--stdin"];
            let now = to.and_then(|to| repo.run(None, &args, Some(&link_bytes(&to))).ok());
            let ours = now.is_some_and(|n| n == d.object_from || n == d.object_to);
            (d.path.clone(), ours)
        })
        .collect();
    let there: Vec<Differs> = (all.into_iter())
        .filter(|d| kind(d).is_ok_and(|m| m.is_file()))
        .collect();
    // One name on a line, read by git as it reads the files; asked for one by one where it can't.
    let plain = |d: &&Differs| !d.path.contains('\n') && !d.path.starts_with('"');
    let lines: String = (there.iter().filter(plain))
        .map(|d| format!("{}\n", d.path))
        .collect();
    let args = ["hash-object", "--stdin-paths"];
    let hashes = repo
        .run(None, &args, Some(lines.as_bytes()))
        .unwrap_or_default();
    let hashes: Vec<&str> = hashes.lines().collect();
    let all = hashes.len() == there.iter().filter(plain).count();
    let mut hashes = hashes.into_iter();
    Ok((there.iter())
        .map(|d| {
            let now = match all && plain(&d) {
                true => hashes.next().map(str::to_string),
                false => {
                    let args = ["hash-object", "--", d.path.as_str()];
                    repo.run(None, &args, None).ok()
                }
            };
            let ours = now.is_some_and(|n| n == d.object_from || n == d.object_to);
            (d.path.clone(), ours)
        })
        .chain(links)
        .collect())
}

/// Where a link leads, as git keeps it.
fn link_bytes(to: &Path) -> Vec<u8> {
    #[cfg(unix)]
    return std::os::unix::ffi::OsStrExt::as_bytes(to.as_os_str()).to_vec();
    #[cfg(not(unix))]
    to.to_string_lossy().replace('\\', "/").into_bytes()
}

/// Have nothing at `at`: a file or a link that isn't `ours` is set aside.
fn clear(at: &Path, ours: impl FnOnce() -> bool) -> std::io::Result<()> {
    let meta = match std::fs::symlink_metadata(at) {
        Ok(m) => m,
        Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => {
            return Ok(());
        }
        Err(e) => return Err(e),
    };
    if meta.is_dir() {
        // A repository's empty place, or a folder with something of somebody's in it.
        return std::fs::remove_dir(at);
    }
    if meta.is_file() && meta.len() == 0 || ours() {
        return std::fs::remove_file(at);
    }
    let name = at.file_name().unwrap_or_default().to_string_lossy();
    let aside = (1..100)
        .map(|n| match n {
            1 => at.with_file_name(format!("{name}.kept")),
            n => at.with_file_name(format!("{name}.kept-{n}")),
        })
        .find(|p| std::fs::symlink_metadata(p).is_err())
        .ok_or_else(|| std::io::Error::other("too many kept beside it"))?;
    std::fs::rename(at, aside)
}

/// Put the kept file `from` back at `at`. It stays kept: this may have to be done again.
fn put(from: &Path, at: &Path, ours: impl FnOnce() -> bool) -> std::io::Result<()> {
    if same(from, at) {
        return Ok(());
    }
    clear(at, ours)?;
    if let Some(parent) = at.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::hard_link(from, at).or_else(|_| std::fs::copy(from, at).map(drop))
}

fn same(a: &Path, b: &Path) -> bool {
    let (Ok(x), Ok(y)) = (std::fs::metadata(a), std::fs::symlink_metadata(b)) else {
        return false;
    };
    y.is_file()
        && x.len() == y.len()
        && x.permissions() == y.permissions()
        && std::fs::read(a).ok() == std::fs::read(b).ok()
}

/// Remove the empty folders above `path`, but for the first `within` of them (the top counts).
fn prune(top: &Path, path: &Path, within: usize) {
    let ways: Vec<&Path> = path.ancestors().skip(1).collect();
    for a in ways.iter().take(ways.len().saturating_sub(within)) {
        if std::fs::remove_dir(top.join(a)).is_err() {
            return;
        }
    }
}
