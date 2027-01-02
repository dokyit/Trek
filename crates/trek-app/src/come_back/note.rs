//! Where the user was when an update restarted Trek, so the new version opens there: written as
//! Trek quits for the update, read once by the next launch and deleted before anything is done
//! with it (a launch it broke would otherwise break every one after it).
//!
//! One file in the data folder, `return-note.json`, the user's alone (0600), as the Browser's tabs
//! are kept. What's in it: names of pages, ids, paths and positions. Never a word of a thread, a
//! title or what was typed (that's kept with the messages, `store::Unsent`).
//!
//! It counts only for the launch it was written for: the version it names is the one running now,
//! and it's minutes old ([`take`]). Any other launch opens as it always does.

use crate::cover::Covered;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use trek_window_place::Placement;

/// The file's name in the data folder.
pub const FILE: &str = "return-note.json";

/// The format this build writes. One of another format is deleted unread.
pub const FORMAT: u32 = 1;

/// How long after it was written it still says where the user is. A restart takes seconds; on
/// Windows the folder's swap can wait a while for a virus scanner.
pub const FRESH_MS: i64 = 10 * 60 * 1000;

/// The most windows put back, and the most rows opened again in one thread.
pub const MAX_WINDOWS: usize = 12;
pub const MAX_OPEN: usize = 200;

/// The largest file read: what's written is a few kilobytes at the very most.
const MAX_BYTES: u64 = 256 * 1024;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReturnNote {
    pub format: u32,
    /// The version the restart was for.
    pub version: String,
    /// The version that wrote it.
    pub from: String,
    /// When, in milliseconds since 1970.
    pub at: i64,
    /// The page of the main window.
    pub page: Page,
    /// The main window was on the editor, at this folder, with `page` behind it.
    #[serde(default)]
    pub editor: Option<PathBuf>,
    /// The place in each transcript the main window showed (two in a split).
    #[serde(default)]
    pub places: Vec<Place>,
    /// The tools panel, when it was open.
    #[serde(default)]
    pub panel: Option<Panel>,
    /// The threads with a window of their own.
    #[serde(default)]
    pub windows: Vec<Window>,
    /// The main window as the update's painting covers it, with motion on.
    #[serde(default)]
    pub cover: Option<Covered>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Page {
    /// A new thread: the folder of its project, if it's in one.
    Draft {
        project: Option<PathBuf>,
    },
    Thread {
        id: String,
    },
    /// Settings, by the page's own name.
    Settings {
        page: String,
    },
    Basecamp,
    Notes,
    Designs,
    Study,
    Bots,
    File {
        path: PathBuf,
    },
    /// A plugin's page.
    Plugin {
        plugin: String,
        page: String,
    },
}

/// Where a transcript was scrolled to. At its end there's none: that's where it opens.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Place {
    pub thread: String,
    /// The item at the top: its id, or its position in history that has no ids of its own yet (a
    /// thread read from another app and never continued here).
    pub item: String,
    pub index: usize,
    /// Which of its parts: a long answer is several rows.
    #[serde(default)]
    pub part: usize,
    /// How far into that row, in points.
    #[serde(default)]
    pub offset: f32,
    /// The rows that were open, by their items' ids.
    #[serde(default)]
    pub open: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Panel {
    /// The tool in front, by its name.
    pub tool: String,
    /// It filled the window.
    #[serde(default)]
    pub full: bool,
}

/// A thread's own window.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Window {
    pub thread: String,
    #[serde(default)]
    pub at: Option<Placement>,
    #[serde(default)]
    pub place: Option<Place>,
    /// It was in front of the main window.
    #[serde(default)]
    pub front: bool,
}

pub fn path() -> PathBuf {
    trek_core::paths::data_dir().join(FILE)
}

/// Write `note` at `path`, the user's alone.
pub fn write(path: &Path, note: &ReturnNote) -> std::io::Result<()> {
    let mut note = note.clone();
    note.windows.truncate(MAX_WINDOWS);
    for place in
        (note.places.iter_mut()).chain(note.windows.iter_mut().filter_map(|w| w.place.as_mut()))
    {
        place.open.truncate(MAX_OPEN);
    }
    let json = serde_json::to_vec(&note).map_err(std::io::Error::other)?;
    trek_private::write(path, &json)
}

/// The note at `path`, for the launch of `version` at `now`, and the file is gone: whatever it
/// said, the next launch finds none. `None` when there's nothing to go back to: no file, one that
/// can't be read, another version's, an old one. One that can't be deleted isn't followed either,
/// as it would be at every launch.
pub fn take(path: &Path, version: &str, now: i64) -> Option<ReturnNote> {
    let bytes = bytes(path)?;
    if let Err(e) = std::fs::remove_file(path) {
        tracing::warn!("return note: can't delete {}: {e}", path.display());
        return None;
    }
    read(bytes, version, now)
}

/// The same note with the file left as it is, for [`take`] to read and delete.
pub fn peek(path: &Path, version: &str, now: i64) -> Option<ReturnNote> {
    read(bytes(path)?, version, now)
}

/// What's in the file, if there is one.
fn bytes(path: &Path) -> Option<std::io::Result<Vec<u8>>> {
    Some(match std::fs::metadata(path) {
        Ok(meta) if meta.is_file() && meta.len() <= MAX_BYTES => std::fs::read(path),
        Ok(_) => Err(std::io::Error::other("not a note")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None,
        Err(e) => Err(e),
    })
}

fn read(bytes: std::io::Result<Vec<u8>>, version: &str, now: i64) -> Option<ReturnNote> {
    let note: ReturnNote = bytes
        .and_then(|b| serde_json::from_slice(&b).map_err(std::io::Error::other))
        .inspect_err(|e| tracing::warn!("return note: unreadable: {e}"))
        .ok()?;
    let age = now - note.at;
    if note.format != FORMAT || note.version != version || note.from == version {
        tracing::info!("return note: for {}, not this launch", note.version);
        return None;
    }
    // A clock set back since is no reason to trust it.
    if !(0..=FRESH_MS).contains(&age) {
        tracing::info!("return note: {} s old, left alone", age / 1000);
        return None;
    }
    Some(note)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note() -> ReturnNote {
        ReturnNote {
            format: FORMAT,
            version: "0.4.85".into(),
            from: "0.4.84".into(),
            at: 1_000_000,
            page: Page::Thread { id: "t1".into() },
            editor: Some("/work/app".into()),
            places: vec![Place {
                thread: "t1".into(),
                item: "i7".into(),
                index: 7,
                part: 2,
                offset: 31.5,
                open: vec!["i3".into()],
            }],
            panel: Some(Panel {
                tool: "git".into(),
                full: false,
            }),
            windows: vec![Window {
                thread: "t2".into(),
                at: None,
                place: None,
                front: true,
            }],
            cover: Some(Covered {
                dark: true,
                width: 1280.,
                height: 820.,
                scale: 2.,
            }),
        }
    }

    fn file(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("trek-return-note-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join(name)
    }

    #[test]
    fn its_read_once_by_the_launch_it_was_written_for() {
        let path = file("once.json");
        write(&path, &note()).unwrap();
        assert!(trek_private::is_private(&path).unwrap());
        assert_eq!(take(&path, "0.4.85", 1_004_000), Some(note()));
        assert!(!path.exists());
        assert_eq!(take(&path, "0.4.85", 1_005_000), None, "a second launch");
    }

    /// Whatever is wrong with it, it's gone after one look.
    #[test]
    fn one_that_isnt_for_this_launch_is_deleted_and_says_nothing() {
        let path = file("other.json");
        let late = FRESH_MS + 1;
        for (what, version, now) in [
            (
                "the swap failed: the old version again",
                "0.4.84",
                1_004_000,
            ),
            ("a version after it", "0.4.86", 1_004_000),
            ("an old one", "0.4.85", 1_000_000 + late),
            ("a clock set back", "0.4.85", 999_000),
        ] {
            write(&path, &note()).unwrap();
            assert_eq!(take(&path, version, now), None, "{what}");
            assert!(!path.exists(), "{what}");
        }
        for text in ["", "{", "{\"format\":1}", "null"] {
            std::fs::write(&path, text).unwrap();
            assert_eq!(take(&path, "0.4.85", 1_004_000), None, "{text:?}");
            assert!(!path.exists(), "{text:?}");
        }
        write(
            &path,
            &ReturnNote {
                format: FORMAT + 1,
                ..note()
            },
        )
        .unwrap();
        assert_eq!(take(&path, "0.4.85", 1_004_000), None, "another format");
        assert!(!path.exists());
    }

    /// A restart of the version that's running isn't an update's.
    #[test]
    fn a_note_from_the_running_version_is_no_update() {
        let path = file("same.json");
        let same = ReturnNote {
            from: "0.4.85".into(),
            ..note()
        };
        write(&path, &same).unwrap();
        assert_eq!(take(&path, "0.4.85", 1_004_000), None);
    }
}
