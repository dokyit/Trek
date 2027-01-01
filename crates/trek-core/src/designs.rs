//! Designs: boards of screens, laid side by side to be looked at and walked with the arrow keys.
//!
//! A board is a folder in the data folder's `designs/`, plain files as Notes keeps them:
//!
//! ```text
//! designs/booking-app/
//!   board.json                  its name, and each frame's name, place, size and kind
//!   frames/<id>/base.png        the frame's picture, at the sharpness it came with
//!   frames/<id>/small.png       the same, small: a board opens on these
//!   frames/<id>/page.html       the page itself, where a frame is one, and `files.json`, what it
//!                               loads, by name, from `files/` (`page`)
//! ```
//!
//! `board.json` is written whole beside itself and swapped in, so a crash can't leave half a
//! board. A frame's pictures are there before `board.json` names the frame. Archiving a frame
//! moves it from one list in `board.json` to the other and touches no picture, so no key ever
//! deletes anything. Only the steps of a page that was drawn are cleared (`tidy`). Fields this Trek doesn't know, a newer one's, are kept as they are.

pub mod chat;
pub mod export;
pub mod faults;
pub mod fetch;
pub mod given;
pub mod hand;
pub mod page;
pub mod part;
pub mod real;
pub mod seek;
pub mod still;
pub mod style;
pub mod tidy;
pub mod walk;
pub mod work;

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

/// Points between two frames of a row. With this a 1440-point page is as wide as three
/// 390-point phones and the gaps between them, so rows of both line up.
pub const GAP: f32 = 135.;
/// Points between two rows.
pub const ROW_GAP: f32 = 300.;
/// How long a small picture is on its long side, in pixels.
pub const SMALL_PX: u32 = 256;
/// The most a picture brought in may weigh on disk.
pub const PICTURE_CAP: u64 = 64 << 20;
/// The most pixels a picture brought in may have (a 1440-point page 17,000 points long, at 2×).
pub const PIXEL_CAP: u64 = 100_000_000;

const BOARD_FILE: &str = "board.json";
const BASE: &str = "base.png";
const SMALL: &str = "small.png";

type Rest = serde_json::Map<String, serde_json::Value>;

/// What a frame is a picture of.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Web,
    Tablet,
    Phone,
    /// One part of a page.
    Part,
    Picture,
    /// A newer Trek's, by its name.
    #[serde(untagged)]
    Other(String),
}

impl Kind {
    /// A page's kind, by how wide it was shown.
    pub fn of_width(w: f32) -> Kind {
        match w {
            w if w <= 500. => Kind::Phone,
            w if w <= 1024. => Kind::Tablet,
            _ => Kind::Web,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Frame {
    pub id: String,
    pub name: String,
    pub x: f32,
    pub y: f32,
    /// Its size in points: what it measured where it came from.
    pub w: f32,
    pub h: f32,
    pub kind: Kind,
    /// The page's address, for one brought in from the Browser.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    /// When it was brought in, in milliseconds since the epoch.
    #[serde(default)]
    pub added: i64,
    /// It's a page, kept in the frame's folder (`page`): its picture is made from it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub page: bool,
    /// Other ways it could be, to choose from (`work`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub takes: Vec<work::Take>,
    /// The take that was kept, by name: it's what the frame shows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kept: Option<String>,
    /// Something of it is ready that hasn't been looked at.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub fresh: bool,
    /// The changes that were asked for and made, first to last: who builds it is told (`hand`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub asked: Vec<Asked>,
    /// Which of the pages that were asked for together it is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drawn: Option<Drawn>,
    /// An agent has drawn over what came in: it's no longer what is at `from`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub redrawn: bool,
    /// Trek opened it itself, for this address: where that led may be another one (`from`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seen_for: Option<String>,
    /// It was looked at as an example to learn from: it isn't what a later request is about.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub example: bool,
    /// The group it's in, by the name someone gave that.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    #[serde(flatten)]
    pub rest: Rest,
}

/// Its agent knew it as `work::page_file(n)`, and so do the links of the others.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Drawn {
    /// What was asked for, by the thread or the folder it was drawn in.
    pub by: String,
    pub n: usize,
}

/// A change someone asked for, in their words.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Asked {
    /// The part it was about (`part::Part::name`); none: the whole page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part: Option<String>,
    pub words: String,
}

impl Frame {
    /// Whether it shows something as it is, and nothing an agent drew.
    pub fn is_real(&self) -> bool {
        // A board from before `drawn` and `redrawn` knows only what was asked for.
        let drawn_before = self.from.is_none() && !self.asked.is_empty();
        self.drawn.is_none() && !self.redrawn && !drawn_before
    }

    pub fn new(id: String, name: &str, kind: Kind, (w, h): (f32, f32)) -> Frame {
        Frame {
            id,
            name: name.to_string(),
            x: 0.,
            y: 0.,
            w,
            h,
            kind,
            from: None,
            added: 0,
            page: false,
            takes: vec![],
            kept: None,
            fresh: false,
            asked: vec![],
            drawn: None,
            redrawn: false,
            seen_for: None,
            example: false,
            group: None,
            rest: Rest::default(),
        }
    }

    /// Whether this Trek can lay it out.
    fn sound(&self) -> bool {
        let plain =
            |id: &str| !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
        let size = |w: f32, h: f32| w.is_finite() && h.is_finite() && w >= 1. && h >= 1.;
        let takes = self.takes.iter().all(|t| plain(&t.id) && size(t.w, t.h));
        takes
            && plain(&self.id)
            && [self.x, self.y, self.w, self.h]
                .iter()
                .all(|v| v.is_finite())
            && self.w >= 1.
            && self.h >= 1.
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Board {
    pub name: String,
    #[serde(default)]
    pub frames: Vec<Frame>,
    /// Frames put away. They can come back to where they were.
    #[serde(default)]
    pub archived: Vec<Frame>,
    #[serde(flatten)]
    pub rest: Rest,
}

impl Board {
    /// The frame `id`, or the take of one that has this id, as a frame.
    pub fn shown(&self, id: &str) -> Option<Frame> {
        if let Some(f) = self.frame(id) {
            return Some(f.clone());
        }
        self.frames.iter().find_map(|f| {
            let t = f.takes.iter().find(|t| t.id == id)?;
            let mut shown = Frame::new(t.id.clone(), &t.name, f.kind.clone(), (t.w, t.h));
            shown.page = !t.picture;
            Some(shown)
        })
    }

    pub fn frame(&self, id: &str) -> Option<&Frame> {
        self.frames.iter().find(|f| f.id == id)
    }

    /// Every id that has files of its own: the frames, those put away, and all their takes.
    pub fn ids(&self) -> impl Iterator<Item = &String> {
        let all = self.frames.iter().chain(&self.archived);
        all.flat_map(|f| std::iter::once(&f.id).chain(f.takes.iter().map(|t| &t.id)))
    }

    /// Where a new frame of `size` goes: right of `beside` in its row, or of the last row's last
    /// frame, past whatever stands there already. A new board starts at the corner.
    pub fn place(&self, beside: Option<&str>, (w, h): (f32, f32)) -> (f32, f32) {
        let last = || {
            let y = self.frames.iter().map(|f| f.y).fold(f32::MIN, f32::max);
            (self.frames.iter().filter(|f| f.y == y))
                .max_by(|a, b| (a.x + a.w).total_cmp(&(b.x + b.w)))
        };
        let Some(at) = beside.and_then(|id| self.frame(id)).or_else(last) else {
            return (0., 0.);
        };
        let (mut x, y) = (at.x + at.w + GAP, at.y);
        // Each pass clears at least one frame for good, as x only grows.
        while let Some(right) = (self.frames.iter())
            .filter(|f| {
                x < f.x + f.w + GAP - 0.5 && f.x < x + w + GAP - 0.5 && y < f.y + f.h && f.y < y + h
            })
            .map(|f| f.x + f.w + GAP)
            .reduce(f32::max)
        {
            x = right;
        }
        (x, y)
    }
}

/// A board and the folder it's kept in.
#[derive(Debug, Clone, PartialEq)]
pub struct Kept {
    pub dir: PathBuf,
    pub board: Board,
}

pub fn designs_dir() -> PathBuf {
    crate::paths::data_dir().join("designs")
}

/// Every board in `dir`, by name.
pub fn list_in(dir: &Path) -> Vec<Kept> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return vec![];
    };
    let mut boards: Vec<Kept> = entries
        .flatten()
        .filter_map(|e| match open(&e.path()) {
            Ok(kept) => Some(kept),
            Err(why) => {
                // A folder that isn't a board is nobody's business; a board that can't be read is.
                if e.path().join(BOARD_FILE).exists() {
                    tracing::warn!("board {}: {why}", e.path().display());
                }
                None
            }
        })
        .collect();
    boards.sort_by_cached_key(|b| (b.board.name.to_lowercase(), b.dir.clone()));
    boards
}

/// The board in the folder `dir`. A frame that can't be laid out is an error, not left out: the
/// next save would lose it.
pub fn open(dir: &Path) -> anyhow::Result<Kept> {
    let board: Board = serde_json::from_slice(&std::fs::read(dir.join(BOARD_FILE))?)?;
    let mut ids = std::collections::HashSet::new();
    for f in board.frames.iter().chain(&board.archived) {
        anyhow::ensure!(f.sound(), "frame {:?} can't be laid out", f.id);
        anyhow::ensure!(ids.insert(&f.id), "two frames are {:?}", f.id);
    }
    Ok(Kept {
        dir: dir.to_path_buf(),
        board,
    })
}

/// When anything on the board in `dir` changed last, in milliseconds since the epoch.
pub fn changed_at(dir: &Path) -> i64 {
    let when = |file: &str| {
        let written = std::fs::metadata(dir.join(file)).ok()?.modified().ok()?;
        let since = written.duration_since(std::time::UNIX_EPOCH).ok()?;
        Some(since.as_millis() as i64)
    };
    when(BOARD_FILE).max(when(chat::CHAT_FILE)).unwrap_or(0)
}

/// A new, empty board called `name`, in a folder of its own in `dir`.
pub fn create_in(dir: &Path, name: &str) -> anyhow::Result<Kept> {
    std::fs::create_dir_all(dir)?;
    let slug = slug(name);
    for n in 1..1000 {
        let folder = match n {
            1 => dir.join(&slug),
            n => dir.join(format!("{slug}-{n}")),
        };
        match std::fs::create_dir(&folder) {
            Ok(()) => {
                let kept = Kept {
                    dir: folder,
                    board: Board {
                        name: name.trim().to_string(),
                        ..Board::default()
                    },
                };
                save(&kept)?;
                return Ok(kept);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.into()),
        }
    }
    anyhow::bail!("a thousand boards are called {name:?}")
}

/// A board's folder name for `name`. Never one Windows keeps for itself (`con`, `nul`), as every
/// name has `-board` after a bare word that short.
fn slug(name: &str) -> String {
    let out = letters(name);
    match out.len() {
        0 => "board".into(),
        1..=4 => format!("{out}-board"),
        _ => out,
    }
}

/// `name` for a file: its letters and digits, the rest dashes.
fn letters(name: &str) -> String {
    let mut out = String::new();
    for c in name.to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
        if out.len() >= 40 {
            break;
        }
    }
    out.trim_end_matches('-').to_string()
}

/// Save a board as it is now.
pub fn save(kept: &Kept) -> anyhow::Result<()> {
    Save::of(kept.clone()).write()
}

/// A board as it was at one moment, to be written on whichever thread. However late one gets its
/// turn, it never goes over a later one of the same board.
pub struct Save {
    kept: Kept,
    turn: u64,
}

impl Save {
    pub fn of(kept: Kept) -> Save {
        static TURNS: AtomicU64 = AtomicU64::new(1);
        Save {
            kept,
            turn: TURNS.fetch_add(1, Ordering::Relaxed),
        }
    }

    /// Whole or not at all: written beside the board, on the disk, then moved over it.
    pub fn write(&self) -> anyhow::Result<()> {
        /// The turn each board was last saved at. Held while one is written: one at a time.
        static SAVED: Mutex<Option<HashMap<PathBuf, u64>>> = Mutex::new(None);
        let Save { kept, turn } = self;
        let mut saved = SAVED.lock().unwrap_or_else(|e| e.into_inner());
        let saved = saved.get_or_insert_default();
        if saved.get(&kept.dir).is_some_and(|last| last > turn) {
            return Ok(());
        }
        let new = kept.dir.join("board.json.new");
        write_out(&new, &serde_json::to_vec_pretty(&kept.board)?)?;
        crate::durable::rename(&new, &kept.dir.join(BOARD_FILE))?;
        saved.insert(kept.dir.clone(), *turn);
        Ok(())
    }
}

/// A file whose bytes are on the disk when this returns.
fn write_out(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write as _;
    let mut file = std::fs::File::create(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

/// Write `bytes` as `name` (with `/` between folders) in the folder `of`, where an agent works:
/// whatever it left there, nothing is written anywhere else. A link among the folders is refused,
/// and one with the file's own name is replaced, not followed.
pub fn put(of: &Path, name: &str, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write as _;
    let real = |dir: &Path| match std::fs::symlink_metadata(dir) {
        Ok(there) if there.is_dir() => Ok(true),
        Ok(_) => Err(std::io::Error::other("its folder isn’t one any more.")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    };
    let mut dir = of.to_path_buf();
    if !real(&dir)? {
        return Err(std::io::ErrorKind::NotFound.into());
    }
    let (folders, file) = name.rsplit_once('/').unwrap_or(("", name));
    for folder in folders.split('/').filter(|f| !f.is_empty()) {
        dir.push(folder);
        if !real(&dir)? {
            std::fs::create_dir(&dir)?;
        }
    }
    let new = dir.join(format!(".{}.new", uuid::Uuid::now_v7().simple()));
    let written = (std::fs::File::options().write(true).create_new(true))
        .open(&new)
        .and_then(|mut f| f.write_all(bytes))
        .and_then(|()| std::fs::rename(&new, dir.join(file)));
    if written.is_err() {
        let _ = std::fs::remove_file(&new);
    }
    written
}

/// A frame's picture as it was brought in.
pub fn base(dir: &Path, id: &str) -> PathBuf {
    dir.join("frames").join(id).join(BASE)
}

/// Its small one.
pub fn small(dir: &Path, id: &str) -> PathBuf {
    dir.join("frames").join(id).join(SMALL)
}

/// Have the frame `to` made of the same files as `from`: its page, and its pictures.
pub fn copy_files(dir: &Path, from: &str, to: &str) -> std::io::Result<()> {
    let (from, to) = (dir.join("frames").join(from), dir.join("frames").join(to));
    crate::durable::make_folder(&to)?;
    for name in [page::ENTRY, page::LIST, real::FILE, BASE, SMALL] {
        match crate::durable::copy(&from.join(name), &to.join(name)) {
            // A picture frame has no page, and a small copy can be made again.
            Err(e) if e.kind() == std::io::ErrorKind::NotFound && name != BASE => {}
            done => done?,
        }
    }
    Ok(())
}

/// Keep a frame's picture and its small one in the board's folder: `base`, a PNG, and `small`,
/// one too. `board.json` can name the frame once this returns.
pub fn keep_pictures(dir: &Path, id: &str, base: &[u8], small: &[u8]) -> std::io::Result<()> {
    let folder = dir.join("frames").join(id);
    crate::durable::make_folder(&folder)?;
    for (name, bytes) in [(BASE, base), (SMALL, small)] {
        let new = folder.join(format!("{name}.new"));
        write_out(&new, bytes)?;
        crate::durable::rename(&new, &folder.join(name))?;
    }
    Ok(())
}

/// Frames that stand together under a name, or those that are in no group.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    pub name: Option<String>,
    /// Its frames, as Tab reads them.
    pub frames: Vec<String>,
}

/// The board as its list has it: what's in no group first, then each group where its first
/// frame is.
pub fn groups(frames: &[Frame]) -> Vec<Group> {
    let mut out = vec![Group {
        name: None,
        frames: vec![],
    }];
    let by_id: std::collections::HashMap<&str, &Frame> =
        frames.iter().map(|f| (f.id.as_str(), f)).collect();
    for id in walk::reading(frames) {
        let Some(f) = by_id.get(id.as_str()) else {
            continue;
        };
        match out.iter_mut().find(|g| g.name == f.group) {
            Some(group) => group.frames.push(id),
            None => out.push(Group {
                name: f.group.clone(),
                frames: vec![id],
            }),
        }
    }
    out.retain(|g| !g.frames.is_empty());
    out
}

/// The frames whose names have every word of `query` in them, in the order Tab reads.
pub fn find(frames: &[Frame], query: &str) -> Vec<String> {
    let words: Vec<String> = (query.to_lowercase().split_whitespace())
        .map(str::to_string)
        .collect();
    walk::reading(frames)
        .into_iter()
        .filter(|id| {
            frames.iter().find(|f| &f.id == id).is_some_and(|f| {
                let name = f.name.to_lowercase();
                words.iter().all(|w| name.contains(w))
            })
        })
        .collect()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A folder that goes when the test ends.
    pub struct Tmp(PathBuf);

    impl Tmp {
        pub fn new() -> Tmp {
            let dir = std::env::temp_dir()
                .join(format!("trek-designs-{}", uuid::Uuid::now_v7().simple()));
            std::fs::create_dir_all(&dir).unwrap();
            Tmp(dir)
        }

        pub fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    pub fn temp() -> Tmp {
        Tmp::new()
    }

    /// An agent left links where Trek writes next: nothing of the person's own is written over.
    #[cfg(unix)]
    #[test]
    fn nothing_is_written_through_a_link_an_agent_left() {
        use std::os::unix::fs::symlink;
        let tmp = temp();
        let (work, own) = (tmp.path().join("work"), tmp.path().join("own"));
        std::fs::create_dir_all(work.join("look")).unwrap();
        std::fs::create_dir_all(&own).unwrap();
        std::fs::write(own.join("notes.png"), "mine").unwrap();
        // The file is a link: it's replaced, and what it led to is as it was.
        symlink(own.join("notes.png"), work.join("look/page-1.png")).unwrap();
        put(&work, "look/page-1.png", b"picture").unwrap();
        let read = |p: &Path| std::fs::read_to_string(p).unwrap();
        assert_eq!(read(&work.join("look/page-1.png")), "picture");
        assert_eq!(read(&own.join("notes.png")), "mine");
        // Its folder is one: nothing is written.
        std::fs::remove_dir_all(work.join("look")).unwrap();
        symlink(&own, work.join("look")).unwrap();
        assert!(put(&work, "look/notes.png", b"picture").is_err());
        assert!(put(&work.join("look"), "notes.png", b"picture").is_err());
        assert_eq!(read(&own.join("notes.png")), "mine");
        assert_eq!(std::fs::read_dir(&own).unwrap().count(), 1);

        // The pictures of what was drawn go the same way.
        let board = tmp.path().join("board");
        keep_pictures(&board, "a", b"base", b"small").unwrap();
        let here = [Some("a".to_string()), None, None, None, None];
        assert!(work::look_at(&board, &work, &here, work::page_file).is_err());
        std::fs::remove_file(work.join("look")).unwrap();
        work::look_at(&board, &work, &here, work::page_file).unwrap();
        assert_eq!(read(&work.join("look/page-1.png")), "base");
    }

    fn frame(id: &str, x: f32, y: f32, w: f32, h: f32) -> Frame {
        Frame {
            x,
            y,
            ..Frame::new(id.into(), id, Kind::Phone, (w, h))
        }
    }

    #[test]
    fn a_board_comes_back_as_it_was_saved() {
        let tmp = Tmp::new();
        let mut kept = create_in(tmp.path(), "Booking app").unwrap();
        assert!(kept.dir.ends_with("booking-app"));
        kept.board.frames.push(Frame {
            from: Some("https://example.com/book".into()),
            added: 5,
            ..frame("home", 10., -20., 390., 844.)
        });
        kept.board.archived.push(frame("old", 0., 0., 390., 844.));
        save(&kept).unwrap();
        assert_eq!(open(&kept.dir).unwrap(), kept);
        assert!(!kept.dir.join("board.json.new").exists());
        assert_eq!(list_in(tmp.path()), vec![kept]);
    }

    #[test]
    fn what_an_agent_drew_before_boards_said_so_isnt_real() {
        let asked = Asked {
            part: None,
            words: "A home page".into(),
        };
        let mut f = frame("home", 0., 0., 390., 844.);
        assert!(f.is_real(), "a picture that was dropped on the board");
        f.asked.push(asked);
        assert!(!f.is_real(), "drawn by an agent, on a board from before");
        f.from = Some("https://example.com/".into());
        assert!(f.is_real(), "a page from the Browser");
        f.redrawn = true;
        assert!(!f.is_real());
    }

    #[test]
    fn what_a_newer_trek_wrote_is_kept() {
        let tmp = Tmp::new();
        let dir = tmp.path().join("b");
        std::fs::create_dir(&dir).unwrap();
        let json = r#"{"name":"B","style":"calm","frames":[{"id":"a","name":"A","x":0,"y":0,
            "w":10,"h":10,"kind":"hologram","marks":[1,2]}]}"#;
        std::fs::write(dir.join("board.json"), json).unwrap();
        let kept = open(&dir).unwrap();
        assert_eq!(kept.board.frames[0].kind, Kind::Other("hologram".into()));
        save(&kept).unwrap();
        let again: serde_json::Value =
            serde_json::from_slice(&std::fs::read(dir.join("board.json")).unwrap()).unwrap();
        assert_eq!(again["style"], "calm");
        assert_eq!(again["frames"][0]["kind"], "hologram");
        assert_eq!(again["frames"][0]["marks"], serde_json::json!([1, 2]));
    }

    #[test]
    fn a_late_save_never_goes_over_a_later_one() {
        let tmp = Tmp::new();
        let mut kept = create_in(tmp.path(), "Shop").unwrap();
        kept.board.name = "Before".into();
        let late = Save::of(kept.clone());
        kept.board.name = "After".into();
        save(&kept).unwrap();
        late.write().unwrap();
        assert_eq!(open(&kept.dir).unwrap().board.name, "After");
        // All at once: whichever thread is last, the last board is what's there, and whole.
        let saves: Vec<Save> = (0..24)
            .map(|n| {
                kept.board.name = format!("{n}").repeat(400);
                Save::of(kept.clone())
            })
            .collect();
        std::thread::scope(|s| {
            for save in saves.iter().rev() {
                s.spawn(|| save.write().unwrap());
            }
        });
        assert_eq!(open(&kept.dir).unwrap(), kept);
    }

    #[test]
    fn two_boards_of_one_name_have_a_folder_each() {
        let tmp = Tmp::new();
        let one = create_in(tmp.path(), "Shop").unwrap();
        let two = create_in(tmp.path(), "Shop").unwrap();
        assert_ne!(one.dir, two.dir);
        assert_eq!(list_in(tmp.path()).len(), 2);
        for (name, folder) in [
            ("con", "con-board"),
            ("日本", "board"),
            ("../up", "up-board"),
        ] {
            assert_eq!(slug(name), folder);
        }
    }

    #[test]
    fn a_board_that_cant_be_laid_out_isnt_opened_and_isnt_lost() {
        let tmp = Tmp::new();
        let mut kept = create_in(tmp.path(), "Odd one").unwrap();
        kept.board.frames.push(frame("../up", 0., 0., 10., 10.));
        save(&kept).unwrap();
        assert!(open(&kept.dir).is_err(), "an id is a folder's name");
        kept.board.frames = vec![frame("a", 0., 0., 0., 10.)];
        save(&kept).unwrap();
        assert!(open(&kept.dir).is_err(), "no width");
        assert!(list_in(tmp.path()).is_empty());
        assert!(kept.dir.join("board.json").exists());
    }

    #[test]
    fn a_new_frame_stands_beside_the_picked_one_and_on_nothing() {
        let mut b = Board::default();
        assert_eq!(b.place(None, (390., 844.)), (0., 0.));
        b.frames = vec![
            frame("a", 0., 0., 390., 844.),
            frame("b", 525., 0., 390., 844.),
            frame("c", 0., 1144., 390., 844.),
        ];
        assert_eq!(b.place(None, (390., 844.)), (525., 1144.));
        assert_eq!(b.place(Some("a"), (1440., 900.)), (1050., 0.));
        assert_eq!(b.place(Some("b"), (390., 844.)), (1050., 0.));
        // A gap too narrow for it is passed over.
        b.frames.push(frame("d", 1300., 0., 390., 844.));
        assert_eq!(b.place(Some("a"), (390., 844.)), (1825., 0.));
    }

    #[test]
    fn find_reads_names_by_their_words() {
        let mut frames = vec![
            frame("1", 0., 0., 100., 100.),
            frame("2", 200., 0., 100., 100.),
        ];
        frames[0].name = "Book a time".into();
        frames[1].name = "What’s on".into();
        assert_eq!(find(&frames, "TIME bo"), ["1"]);
        assert_eq!(find(&frames, ""), ["1", "2"]);
        assert!(find(&frames, "nothing").is_empty());
    }

    #[test]
    fn a_group_is_listed_where_its_first_frame_is() {
        let mut frames: Vec<Frame> = (0..5)
            .map(|n| frame(&n.to_string(), n as f32 * 200., 0., 100., 100.))
            .collect();
        frames[1].group = Some("Shop".into());
        frames[2].group = Some("App".into());
        frames[4].group = Some("Shop".into());
        let all = groups(&frames);
        let all: Vec<_> = (all.iter())
            .map(|g| (g.name.as_deref(), g.frames.join(" ")))
            .collect();
        assert_eq!(
            all,
            [
                (None, "0 3".to_string()),
                (Some("Shop"), "1 4".into()),
                (Some("App"), "2".into())
            ]
        );
        // A board nobody grouped anything on says nothing of groups, on the disk either.
        let plain = serde_json::to_string(&frames[0]).unwrap();
        assert!(!plain.contains("group"), "{plain}");
        assert!(groups(&[]).is_empty());
    }

    #[test]
    fn a_frames_pictures_are_in_its_own_folder() {
        let tmp = Tmp::new();
        keep_pictures(tmp.path(), "a", b"big", b"small").unwrap();
        assert_eq!(std::fs::read(base(tmp.path(), "a")).unwrap(), b"big");
        assert_eq!(std::fs::read(small(tmp.path(), "a")).unwrap(), b"small");
    }
}
