//! The index of a folder that work comes back into. The user's own git may write it at any moment,
//! so it's changed only while Trek holds git's own lock on it (`index.lock`), and a commit, a
//! checkout or anything staged waits until the folder is whole.

use super::{differs, staged};
use crate::checkpoint::{Repo, TempIndex};
use crate::durable;
use anyhow::{Context as _, Result, bail};
use std::collections::HashSet;
use std::io::{ErrorKind, Write as _};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Git's lock on a folder's index, held for move `id`. It says whose it is: one left when Trek
/// stopped halfway is taken over by the same move, which is undone then.
pub(super) struct Lock(PathBuf);

impl Lock {
    pub(super) fn take(repo: &Repo, id: &str) -> Result<Lock> {
        let at = repo.index_file().with_extension("lock");
        let says = format!("trek-carry {id}\n");
        for n in 0..20 {
            if n > 0 {
                std::thread::sleep(Duration::from_millis(250));
            }
            if place(repo, &at, &says).context("couldn't lock git's index")? {
                return Ok(Lock(at));
            }
        }
        bail!("another git is using this folder ({})", at.display())
    }

    /// Take away what `id` left of a lock.
    pub(super) fn clear(repo: &Repo, id: &str) {
        let at = repo.index_file().with_extension("lock");
        if std::fs::read_to_string(&at).is_ok_and(|s| s == format!("trek-carry {id}\n")) {
            let _ = std::fs::remove_file(&at);
        }
    }
}

impl Drop for Lock {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Whether the lock is there now, and says `says`. It never exists without saying it, where files
/// can be linked.
fn place(repo: &Repo, at: &Path, says: &str) -> std::io::Result<bool> {
    let new = repo.index_file().with_file_name("index.trek-lock");
    std::fs::write(&new, says)?;
    let linked = std::fs::hard_link(&new, at);
    let _ = std::fs::remove_file(&new);
    let made = match linked {
        Err(e) if e.kind() != ErrorKind::AlreadyExists => std::fs::File::options()
            .write(true)
            .create_new(true)
            .open(at)
            .and_then(|mut f| {
                // One that doesn't say whose it is would never be taken away.
                (f.write_all(says.as_bytes())).inspect_err(|_| _ = std::fs::remove_file(at))
            }),
        linked => linked,
    };
    match made {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == ErrorKind::AlreadyExists => {
            Ok(std::fs::read_to_string(at).is_ok_and(|s| s == says))
        }
        // Windows, while another program is taking its own away.
        Err(e) if e.kind() == ErrorKind::PermissionDenied && at.exists() => Ok(false),
        Err(e) => Err(e),
    }
}

/// Have the index say what the last commit does.
pub(super) fn unstage(repo: &Repo, _held: &Lock) -> Result<()> {
    let index = TempIndex::new();
    repo.copy_index(&index)?;
    repo.run(Some(&index), &["reset", "-q"], None)?;
    put(index.path(), repo.index_file()).context("couldn't write git's index")
}

/// What was staged since the index was kept as `was`, and isn't only what the last commit `head`
/// has: the lines that put it into another index.
pub(super) fn staged_since(repo: &Repo, was: &Path, head: &str) -> Result<String> {
    let kept = TempIndex::new();
    copy(was, kept.path())?;
    let then = repo.run(Some(&kept), &["write-tree"], None)?;
    let now = staged(repo).context("couldn't read what is staged")?;
    let since = differs(repo, &then, &now)?;
    let since: HashSet<&str> = since.iter().map(|d| d.path.as_str()).collect();
    Ok((differs(repo, head, &now)?.iter())
        .filter(|d| since.contains(d.path.as_str()))
        .map(|d| format!("{} {}\t{}\0", d.to, d.object_to, d.path))
        .collect())
}

/// Have the index be `was` again, with `since` ([`staged_since`]) still staged.
pub(super) fn put_back(repo: &Repo, was: &Path, since: &str, _held: &Lock) -> Result<()> {
    let index = TempIndex::new();
    copy(was, index.path())?;
    if !since.is_empty() {
        let args = ["update-index", "-z", "--index-info"];
        repo.run(Some(&index), &args, Some(since.as_bytes()))?;
    }
    Ok(put(index.path(), repo.index_file())?)
}

fn put(from: &Path, index: &Path) -> std::io::Result<()> {
    let new = index.with_file_name("index.trek");
    copy(from, &new)?;
    std::fs::rename(&new, index)
}

/// With its own modification time, which git goes by to see what changed just after it was
/// written.
pub(super) fn copy(from: &Path, to: &Path) -> std::io::Result<()> {
    durable::copy(from, to)?;
    let written = std::fs::metadata(from)?.modified()?;
    let to = std::fs::File::options().write(true).open(to)?;
    to.set_modified(written)
}
