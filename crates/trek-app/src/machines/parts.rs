//! What a machine's transcript says beyond Trek's own items, for the thread view here to draw its
//! components as it draws this computer's: a card's buttons, the files a turn changed, its
//! "Verified" badge, the lines an edit touched, the pictures and videos of a message, what
//! `watch_video` saw. `map_items` fills a [`Parts`] beside the rows; the view takes from it
//! what it otherwise reads from this computer's disk, git or database.
//!
//! Everything here is another computer's word. Its paths are never looked for on this disk
//! (`media` asks the machine for the files), and of its addresses only web ones are kept.

use crate::pr_card::{self, Card, Check, CheckState, Commit, Kind, Phase, Stage};
use std::borrow::Cow;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use trek_core::changes::{Counted, FileChange, FileStatus, TurnChanges};
use trek_core::lineage::{self, Link};
use trek_core::store::{Item, ToolStatus};
use trek_core::verification::Verdict;
use trek_i18n::t;
use trek_remote as tr;

use super::files::{self, SentCopy};

/// What the rows of one machine thread need beside their items.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Parts {
    /// The buttons each card (by its row's id) offers now.
    pub actions: HashMap<String, Vec<tr::CardActionKind>>,
    /// What each turn changed, and how its verification went, by its end's item id.
    pub changes: HashMap<String, Arc<TurnChanges>>,
    pub verified: HashMap<String, Verdict>,
    /// What each message carries, by its item id.
    pub messages: HashMap<String, Message>,
    /// What each finished `watch_video` call saw, by call id.
    pub watched: HashMap<String, tr::WatchedVideo>,
    /// Lines each edit added and removed, by call id.
    pub lines: HashMap<String, (u32, u32)>,
    /// Calls whose row came with only the end of their output, by call id: how long the whole is
    /// (`None`: likely cut, by a machine that doesn't say).
    pub cut: HashMap<String, Option<u64>>,
}

/// A file of a message: here, or still on the machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Attached {
    /// Sent from here: this computer's own file.
    Here(PathBuf),
    /// The machine's: its path there (a picture's: the image's number in the message).
    There(String),
}

/// The pictures and videos of a message, and the files here its words name.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Message {
    pub pictures: Vec<Attached>,
    pub videos: Vec<Attached>,
    /// This computer's own files it sent, as the message names them.
    pub files: Vec<PathBuf>,
    /// How many of its pictures a machine too old to send them has.
    pub untold: u32,
}

impl Message {
    /// `words`, and how many pictures came with them that aren't shown.
    pub fn counted<'a>(&self, words: &'a str) -> Cow<'a, str> {
        match self.untold {
            0 => words.into(),
            n => format!("{words}\n\n({})", t!("composer-images", count = n)).into(),
        }
    }
}

/// Whether a row with this id would be read as a card or link of Trek's own.
pub(super) fn poses(id: &str) -> bool {
    pr_card::of_row(id).is_some()
        || crate::paper_card::of_row(id).is_some()
        || lineage::of_row(id).is_some()
}

/// A web address, as it is; anything else (`file:`, `javascript:`, a path) is dropped: a card's
/// button would open it.
fn web(url: Option<&String>) -> Option<String> {
    url.filter(|u| {
        let lower = u.to_ascii_lowercase();
        lower.starts_with("https://") || lower.starts_with("http://")
    })
    .cloned()
}

/// The machine's card as this computer's `pr_card` draws it. `None` for a kind or phase this
/// Trek doesn't know, or one it can't draw: its one line stands for it.
pub fn card(sent: &tr::RemoteCard) -> Option<(String, String)> {
    let state = |s: tr::CardCheckState| match s {
        tr::CardCheckState::Queued => CheckState::Queued,
        tr::CardCheckState::Running => CheckState::Running,
        tr::CardCheckState::Pass => CheckState::Pass,
        tr::CardCheckState::Fail => CheckState::Fail,
        tr::CardCheckState::Skipped => CheckState::Skipped,
    };
    let card = Card {
        kind: match sent.kind {
            tr::CardKind::Pr => Kind::Pr,
            tr::CardKind::Release => Kind::Release,
            tr::CardKind::Run => Kind::Run,
            tr::CardKind::Other => return None,
        },
        phase: match sent.phase {
            tr::CardPhase::Creating => Phase::Creating,
            tr::CardPhase::Open => Phase::Open,
            tr::CardPhase::Checking => Phase::Checking,
            tr::CardPhase::Conflicted => Phase::Conflicted,
            tr::CardPhase::Ready => Phase::Ready,
            tr::CardPhase::Merging => Phase::Merging,
            tr::CardPhase::Merged => Phase::Merged,
            tr::CardPhase::Closed => Phase::Closed,
            tr::CardPhase::Releasing => Phase::Releasing,
            tr::CardPhase::Published => Phase::Published,
            tr::CardPhase::Passed => Phase::Passed,
            tr::CardPhase::Failed => Phase::Failed,
            tr::CardPhase::Other => return None,
        },
        title: sent.title.clone(),
        number: sent.number,
        url: web(sent.url.as_ref()),
        head: sent.head.clone(),
        base: sent.base.clone(),
        repo: sent.repo.clone(),
        commits: sent.commits,
        history: sent
            .history
            .iter()
            .map(|c| Commit {
                title: c.title.clone(),
                oid: c.oid.clone(),
                author: c.author.clone(),
                committed_ms: c.committed_ms,
            })
            .collect(),
        added: sent.added,
        removed: sent.removed,
        checks: sent
            .checks
            .iter()
            .map(|c| Check {
                name: c.name.clone(),
                state: state(c.state),
                // Never beside a check that failed or is still at work, whatever is sent.
                cancelled: c.cancelled && c.state == tr::CardCheckState::Skipped,
            })
            .collect(),
        conflicts: sent.conflicts.clone(),
        resolved: sent.resolved.clone(),
        resolving: sent.resolving,
        merging: sent.merging,
        branch_deleted: sent.branch_deleted,
        step: sent.step.clone(),
        version: sent.version.clone(),
        channel: sent.channel.clone(),
        stages: sent
            .stages
            .iter()
            .map(|s| Stage {
                label: s.label.clone(),
                state: state(s.state),
                started_ms: s.started_ms,
                ended_ms: s.ended_ms,
            })
            .collect(),
        subject: sent.subject.clone(),
        event: sent.event.clone(),
        created_ms: sent.created_ms,
        phase_at_ms: sent.phase_at_ms,
        started_ms: sent.started_ms,
        ended_ms: sent.ended_ms,
        // Where `gh` runs is the machine's affair: nothing of the card runs here.
        ..Card::default()
    };
    let row = pr_card::row_id(&sent.key);
    let detail = serde_json::to_string(&card).ok()?;
    pr_card::read(&row, &detail)?;
    Some((row, detail))
}

/// The row of a card (`row` and `detail` as `card` or `paper` made them).
pub(super) fn row(row: String, title: &str, detail: String) -> Item {
    Item::Tool {
        id: row,
        title: title.into(),
        detail,
        output: String::new(),
        status: ToolStatus::Done,
    }
}

/// A Paper card's row, from the machine's: `item` is the notice's item id, which names it here.
pub fn paper(item: &str, shown: &tr::PaperShown) -> Option<(String, String)> {
    // They go in the address Open in Paper opens, so they may only be what Paper's ids are.
    let id = |s: &Option<String>| {
        s.clone().filter(|s| {
            !s.is_empty()
                && s.len() <= 128
                && s.chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
        })
    };
    let card = crate::paper_card::Card {
        file_id: id(&shown.file_id),
        file: shown.file.clone(),
        page: id(&shown.page),
        frames: shown
            .frames
            .iter()
            .take(tr::MAX_PAPER_FRAMES)
            .map(|f| crate::paper::Frame {
                id: f.id.clone(),
                name: f.name.clone(),
                width: f.width,
                height: f.height,
                shot: f.shot.clone(),
            })
            .collect(),
        nodes: vec![],
        loading: shown.loading,
        problem: shown.problem.clone().map(Into::into),
        created_ms: shown.created_ms,
    };
    Some((
        format!("{}{item}", crate::paper_card::ROW),
        serde_json::to_string(&card).ok()?,
    ))
}

/// The row that links to another of the machine's threads (`thread`: its id here).
pub(super) fn link(kind: tr::ThreadLinkKind, thread: &str, title: &str) -> Item {
    let link = match kind {
        tr::ThreadLinkKind::Started => Link::Started,
        tr::ThreadLinkKind::ContinuedIn => Link::ContinuedIn,
        tr::ThreadLinkKind::StartedBy => Link::StartedBy,
        tr::ThreadLinkKind::ContinuedFrom => Link::ContinuedFrom,
    };
    lineage::row(link, thread, title)
}

/// What a turn changed, as its card here takes it.
pub(super) fn changes(files: &[tr::ChangedFile]) -> TurnChanges {
    TurnChanges {
        files: files
            .iter()
            .map(|f| FileChange {
                path: f.path.clone(),
                status: match f.status {
                    tr::FileStatus::Added | tr::FileStatus::Untracked => FileStatus::Added,
                    tr::FileStatus::Modified => FileStatus::Modified,
                    tr::FileStatus::Deleted => FileStatus::Deleted,
                    tr::FileStatus::Renamed => FileStatus::Renamed {
                        from: f.from.clone().unwrap_or_default(),
                    },
                },
                added: f.added,
                removed: f.removed,
                binary: f.binary,
                lines_known: !f.binary,
            })
            .collect(),
        // Its folder is on the machine: nothing here looks for one.
        root: PathBuf::new(),
        counted: Counted::Checkpoints,
    }
}

/// The most pictures, and videos, a message shows here.
const MOST: usize = 64;

/// A message's pictures and videos: this computer's own copy of each it sent, the rest there.
/// `text`: its words as the machine has them.
pub(super) fn message(
    text: &str,
    images: u32,
    image_paths: &[String],
    videos: &[String],
    sent: &[SentCopy],
) -> Message {
    let here = |there: &String| files::here_of(there, sent).map(|p| Attached::Here(p.into()));
    let mut named = vec![];
    if !sent.is_empty() {
        trek_core::media::rewrite_mentions(text, |word| {
            named.extend(files::here_of(word, sent).map(PathBuf::from));
            None
        });
    }
    Message {
        pictures: (0..(images as usize).min(MOST))
            .map(|i| {
                image_paths
                    .get(i)
                    .and_then(here)
                    .unwrap_or_else(|| Attached::There(i.to_string()))
            })
            .collect(),
        videos: videos
            .iter()
            .take(MOST)
            .map(|v| here(v).unwrap_or_else(|| Attached::There(v.clone())))
            .collect(),
        files: named,
        untold: 0,
    }
}

/// A tool row's title as this computer's agents write it, from the verb the machine sent (`op`
/// says "Find" for a search and "Search" for one of the web), so rows group, read and draw alike.
pub(super) fn title(tool: tr::ToolKind, title: &str, watch: bool) -> Option<String> {
    if watch {
        return Some(format!(
            "mcp__{}__{}",
            trek_core::media::VIDEO_SERVER,
            trek_core::media::WATCH_TOOL
        ));
    }
    match (tool, title) {
        (tr::ToolKind::Search, "Find") => Some("Search".into()),
        (tr::ToolKind::Web, "Search") => Some("Search the web".into()),
        _ => None,
    }
}

/// Items of `now` whose rows may be taller or shorter than they were with `was` (cards that moved
/// on, a turn whose files came in after it): the view measures those again, wherever they are.
pub(super) fn moved(was: (&[Item], &Parts), now: &[(String, Item)], parts: &Parts) -> Vec<String> {
    let cards: HashMap<&str, &str> = was
        .0
        .iter()
        .filter_map(|i| match i {
            Item::Tool { id, detail, .. }
                if pr_card::of_row(id).is_some() || crate::paper_card::of_row(id).is_some() =>
            {
                Some((id.as_str(), detail.as_str()))
            }
            _ => None,
        })
        .collect();
    now.iter()
        .filter(|(item, row)| match row {
            Item::Tool { id, detail, .. } => {
                cards.get(id.as_str()).is_some_and(|was| was != detail)
                    || was.1.watched.get(id) != parts.watched.get(id)
            }
            Item::TurnEnd { .. } => was.1.changes.get(item) != parts.changes.get(item),
            Item::User { .. } => was.1.messages.get(item) != parts.messages.get(item),
            _ => false,
        })
        .map(|(item, _)| item.clone())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A pull request's card as another computer sends it, with these checks, read here.
    fn read(checks: serde_json::Value) -> Card {
        let sent: tr::RemoteCard = serde_json::from_value(serde_json::json!({
            "key": "https://github.com/o/r/pull/128",
            "kind": "pr",
            "phase": "open",
            "number": 128,
            "step": "1 check was cancelled",
            "checks": checks,
        }))
        .unwrap();
        let (row, detail) = card(&sent).unwrap();
        pr_card::read(&row, &detail).unwrap()
    }

    #[test]
    fn a_cancelled_check_reads_as_one_when_the_other_computer_says_so() {
        let skipped = serde_json::json!({ "name": "test", "state": "skipped" });
        let mut cancelled = skipped.clone();
        cancelled["cancelled"] = true.into();
        assert_eq!(
            read(serde_json::json!([cancelled])).chip(),
            "#128 Checks cancelled"
        );
        // An older Trek leaves it out: a skipped check, and the words of the card's step.
        let older = read(serde_json::json!([skipped]));
        assert_eq!(older.chip(), "#128 Open");
        assert_eq!(older.step, "1 check was cancelled");
        // A check that failed is never passed over for it.
        let failed = serde_json::json!({ "name": "test", "state": "fail", "cancelled": true });
        assert_eq!(
            read(serde_json::json!([failed])).chip(),
            "#128 1 check failing"
        );
    }
}
