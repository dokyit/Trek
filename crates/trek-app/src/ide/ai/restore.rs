//! What putting the files back to a message's checkpoint would change, for the AI side bar's
//! edit, rewind, undo and retry: worked out off the main thread, then listed (as the harness's
//! composer and transcript list it) so the user picks whether files go back too.

use std::path::PathBuf;
use trek_core::checkpoint::{Change, FileChange};
use trek_i18n::{Said, said, t};

/// Files a tooltip or a card lists before "and N more".
pub const LISTED: usize = 8;

/// The files restoring would change.
#[derive(Debug, Clone)]
pub enum Files {
    Checking,
    Changes(Vec<FileChange>),
    Failed(String),
    /// No checkpoint to put them back from (why).
    Unavailable(String),
}

impl Files {
    /// Nothing to put back: the files are as they were, or can't be.
    pub fn nothing(&self) -> bool {
        match self {
            Files::Unavailable(_) => true,
            Files::Changes(c) => c.iter().all(|f| !acts(f)),
            Files::Checking | Files::Failed(_) => false,
        }
    }
}

/// A change restoring makes (nested repositories and newer files are left as they are).
pub fn acts(f: &FileChange) -> bool {
    !matches!(f.change, Change::Nested | Change::Kept)
}

/// What restoring does to `f`: "revert", "delete", "bring back", "left as is".
pub fn verb(f: &FileChange) -> String {
    match f.change {
        Change::Modified => t!("confirm-file-revert"),
        Change::Added => t!("confirm-file-delete"),
        Change::Deleted => t!("confirm-file-bring-back"),
        Change::Nested | Change::Kept => t!("confirm-file-left"),
    }
}

/// "Restore 3 files", and a tooltip listing them.
pub fn summary(changes: &[FileChange]) -> (String, String) {
    let acting: Vec<&FileChange> = changes.iter().filter(|f| acts(f)).collect();
    let mut tip = t!("composer-restore-tip");
    for f in acting.iter().take(LISTED) {
        tip.push('\n');
        tip.push_str(&match f.change {
            Change::Added => t!("composer-restore-deletes", path = &f.path),
            Change::Deleted => t!("composer-restore-brings-back", path = &f.path),
            _ => t!("composer-restore-reverts", path = &f.path),
        });
    }
    if acting.len() > LISTED {
        tip.push('\n');
        tip.push_str(&t!("composer-restore-more", count = acting.len() - LISTED));
    }
    let n = acting.len();
    (t!("composer-restore-count", n = n), tip)
}

/// The checkpoint `item` of `thread` would restore from (its repository and commit), or why
/// there's none.
pub fn checkpoint(
    ws: &crate::workspace::Workspace,
    thread: &str,
    item: &str,
) -> Result<(PathBuf, String), String> {
    match ws.restorable_checkpoint(thread, item) {
        Some(c) => Ok((c.repo, c.sha)),
        None => Err(ws
            .no_checkpoint(thread, item)
            .unwrap_or(crate::workspace::NoCheckpoint::Missing)
            .explain()
            .shown()
            .into_owned()),
    }
}

/// What restoring to `sha` of `repo` changes (run off the main thread).
pub fn read(repo: PathBuf, sha: String) -> Files {
    let result = trek_core::checkpoint::Repo::find(&repo)
        .ok_or_else(|| anyhow::anyhow!(said!("ide-diff-gone", path = repo.display().to_string())))
        .and_then(|r| r.changes_since(&sha));
    match result {
        Ok(changes) => Files::Changes(changes),
        Err(e) => Files::Failed(Said::of(e.as_ref()).shown().into_owned()),
    }
}
