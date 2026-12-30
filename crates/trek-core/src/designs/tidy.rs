//! Clearing what a page was on its way to being.
//!
//! A page grows in front of the person: each step of it is a frame of its own, with its pictures,
//! and the board goes on to the next (`Board::turn`). Undo goes on with it, so nothing leads back
//! to a step. Three pages leave some forty of them, 30 MB.
//!
//! What stays: all the board names, or its style, or whoever holds the board (undo); and for each
//! request the page as it was before it and as it was after. Only a folder with nothing in it but
//! what Trek puts there goes, and none that's new: a page's files are there before the board
//! names it.

use super::{BASE, BOARD_FILE, SMALL, chat, page, real, style};
use std::collections::HashSet;
use std::path::Path;
use std::time::Duration;

/// How long a step is left alone.
pub const LEFT_FOR: Duration = Duration::from_secs(60 * 60);

/// Clear the steps on the board in `dir` that are older than `left_for`, but for those `in_use`.
/// How many went. A board or a chat that can't be read loses none.
pub fn tidy(dir: &Path, in_use: &HashSet<String>, left_for: Duration) -> anyhow::Result<usize> {
    // As text: a newer Trek's fields may name a frame too.
    let mut named = std::fs::read_to_string(dir.join(BOARD_FILE))?;
    if let Some(learned) = there(&dir.join(style::FOLDER).join(style::LEARNED))? {
        named.push_str(&learned);
    }
    let chat: chat::Chat = match there(&dir.join(chat::CHAT_FILE))? {
        Some(text) => serde_json::from_str(&text)?,
        None => chat::Chat::default(),
    };
    let ends: HashSet<&str> = (chat.notes.iter())
        .flat_map(|n| n.frames.first().into_iter().chain(n.frames.last()))
        .map(String::as_str)
        .collect();
    let mut gone = 0;
    for entry in std::fs::read_dir(dir.join("frames"))?.flatten() {
        let Ok(id) = entry.file_name().into_string() else {
            continue;
        };
        if named.contains(&id) || ends.contains(id.as_str()) || in_use.contains(&id) {
            continue;
        }
        // Not through a link, and nothing that somebody else put there.
        let old = (entry.metadata().and_then(|m| m.modified()).ok())
            .and_then(|at| at.elapsed().ok())
            .is_some_and(|age| age >= left_for);
        if old && entry.file_type().is_ok_and(|t| t.is_dir()) && only_ours(&entry.path()) {
            std::fs::remove_dir_all(entry.path())?;
            gone += 1;
        }
    }
    Ok(gone)
}

/// The file's text, if there is such a file.
fn there(path: &Path) -> std::io::Result<Option<String>> {
    match std::fs::read_to_string(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        read => read.map(Some),
    }
}

/// Whether all there is in a frame's folder is what Trek puts in one.
fn only_ours(folder: &Path) -> bool {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return false;
    };
    let ours = [page::ENTRY, page::LIST, real::FILE, BASE, SMALL];
    entries.into_iter().all(|e| {
        e.is_ok_and(|e| {
            let name = e.file_name();
            let name = name.to_string_lossy();
            e.file_type().is_ok_and(|t| t.is_file())
                && ours.contains(&name.strip_suffix(".new").unwrap_or(&name))
        })
    })
}

#[cfg(test)]
mod tests {
    use super::super::tests::temp;
    use super::super::{Frame, Kind, base, create_in, keep_pictures, save, work::Take};
    use super::*;

    /// A board with a page `now` on it, and a chat that says how it came to be.
    fn board(dir: &Path) -> std::path::PathBuf {
        let mut kept = create_in(dir, "Prices").unwrap();
        let mut f = Frame::new("now".into(), "Prices", Kind::Web, (1440., 900.));
        f.takes = vec![Take {
            id: "another".into(),
            name: "Another way".into(),
            idea: String::new(),
            w: 1440.,
            h: 900.,
            set: 1,
            fresh: false,
            picture: false,
            real: false,
        }];
        kept.board.frames.push(f);
        let away = Frame::new("away".into(), "Old", Kind::Web, (1440., 900.));
        kept.board.archived.push(away);
        save(&kept).unwrap();
        let note = |id: &str, frames: &[&str]| {
            serde_json::json!({ "id": id, "what": "new", "frames": frames, "name": "Prices",
                "asked": [] })
        };
        let notes = [
            note("1", &["waits-1", "step1", "step2", "drawn", "step3", "now"]),
            note("2", &["drawn", "step3", "now"]),
        ];
        let chat = serde_json::json!({ "notes": notes }).to_string();
        std::fs::write(kept.dir.join(chat::CHAT_FILE), chat).unwrap();
        for id in [
            "now", "another", "away", "step1", "step2", "drawn", "step3", "undone",
        ] {
            keep_pictures(&kept.dir, id, b"base", b"small").unwrap();
        }
        kept.dir
    }

    fn left(dir: &Path) -> Vec<String> {
        let mut left: Vec<String> = (std::fs::read_dir(dir.join("frames")).unwrap().flatten())
            .map(|e| e.file_name().into_string().unwrap())
            .collect();
        left.sort();
        left
    }

    #[test]
    fn a_pages_steps_go_and_what_it_was_before_and_after_a_request_stays() {
        let tmp = temp();
        let dir = board(tmp.path());
        let undo = HashSet::from(["undone".to_string()]);
        assert_eq!(tidy(&dir, &undo, LEFT_FOR).unwrap(), 0, "they're new");
        assert_eq!(tidy(&dir, &undo, Duration::ZERO).unwrap(), 3);
        assert_eq!(left(&dir), ["another", "away", "drawn", "now", "undone"]);
        assert!(base(&dir, "now").exists());
    }

    #[test]
    fn a_folder_with_something_of_somebody_elses_stays() {
        let tmp = temp();
        let dir = board(tmp.path());
        std::fs::write(dir.join("frames/step1/notes.txt"), "mine").unwrap();
        std::fs::create_dir(dir.join("frames/step2/more")).unwrap();
        tidy(&dir, &HashSet::new(), Duration::ZERO).unwrap();
        let left = left(&dir);
        assert!(left.contains(&"step1".into()) && left.contains(&"step2".into()));
        assert!(!left.contains(&"step3".into()));
    }

    #[test]
    fn nothing_goes_where_the_board_or_its_chat_cant_be_read() {
        for file in [BOARD_FILE, chat::CHAT_FILE] {
            let tmp = temp();
            let dir = board(tmp.path());
            let all = left(&dir);
            // A board that's cut short may still be text.
            std::fs::write(dir.join(file), [0xff, 0xfe]).unwrap();
            assert!(tidy(&dir, &HashSet::new(), Duration::ZERO).is_err());
            assert_eq!(left(&dir), all, "{file}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_link_isnt_followed() {
        let tmp = temp();
        let dir = board(tmp.path());
        let mine = tmp.path().join("mine");
        std::fs::create_dir(&mine).unwrap();
        std::fs::write(mine.join(BASE), "mine").unwrap();
        std::os::unix::fs::symlink(&mine, dir.join("frames/step9")).unwrap();
        tidy(&dir, &HashSet::new(), Duration::ZERO).unwrap();
        assert!(mine.join(BASE).exists());
    }
}
