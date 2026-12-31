//! What a board's chat keeps beside the words themselves: which frame each request was for, whose
//! thread it was done in, and what came of it.
//!
//! The words are items of a thread of the board's own, as any thread's are. This is a file of its
//! own beside `board.json`, so undoing a change on the board takes nothing back that was said.

use super::work::{Ask, TAKES};
use serde::{Deserialize, Serialize, Serializer};
use std::path::{Path, PathBuf};
use trek_i18n::Said;

pub(super) const CHAT_FILE: &str = "chat.json";

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Chat {
    /// The board's thread, from the first request on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thread: Option<String>,
    #[serde(default)]
    pub notes: Vec<Note>,
}

/// One request.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Note {
    /// The job's.
    pub id: String,
    pub what: What,
    /// The frame it was for, by every id it has had since, the last one last.
    pub frames: Vec<String>,
    /// The frame's name then, and the part's if it was for one.
    pub name: String,
    /// What was asked, item by item: more may be said while it's done.
    pub asked: Vec<String>,
    /// The thread it was done in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worker: Option<String>,
    /// How it went, and the item its answer ends with.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended: Option<(How, String)>,
    /// How long it took, in seconds, when it was done in one go.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub took: Option<u32>,
    /// What's needed to go on with it, or to ask for it again: until it's done, or let go.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub left: Option<Left>,
}

/// A request that isn't done.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Left {
    pub ask: Ask,
    /// The part it's for: its number in each page it was on.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub on: Vec<(String, usize)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub with: Vec<PathBuf>,
    /// The number its versions have in common, and what of it is on the board.
    pub set: u32,
    #[serde(default)]
    pub here: [Option<String>; TAKES],
    #[serde(default)]
    pub came: bool,
    /// The person wants it drawn without what's there already having been seen.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unseen: bool,
    /// What its agent said the page would be, in a sentence, before it was there.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub plan: String,
    /// Why nothing more came of it. None: it's being done, or Trek was closed meanwhile.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wrong: Option<Why>,
}

/// Why nothing more came of a request.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Why {
    pub fault: Fault,
    /// In the words of whoever met it, an agent's or the computer's, where they say more. Saved
    /// as their English alone: a build that knows only a string here would lose the whole chat.
    #[serde(
        default,
        skip_serializing_if = "str::is_empty",
        serialize_with = "in_english"
    )]
    pub said: Said,
}

fn in_english<S: Serializer>(said: &Said, to: S) -> Result<S::Ok, S::Error> {
    to.serialize_str(said)
}

/// What was the matter, as far as it says what the person can do about it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Fault {
    /// Its agent runs on a model of the person's choice, and none is chosen.
    NoModel,
    SignedOut,
    /// Whoever runs the model turned it down: the account, the key or the model isn't right.
    Refused,
    /// The connection was gone for longer than Trek waits.
    Offline,
    /// Whoever runs the model said, for as long as Trek asks, that it can't just now.
    Busy,
    Limit,
    Crashed,
    /// Its answer was longer than its model may write.
    TooLong,
    DiskFull,
    /// It couldn't be written where the board is, for another reason.
    Unsaved,
    NeverBegan,
    /// Its agent failed, for whatever it says.
    Agent,
    /// The person stopped it in its own thread.
    Stopped,
    ThreadGone,
    /// Its agent was done, and there's no page.
    NoPage,
    /// There's a page, and it can't be shown.
    Unshown,
    /// There's a page, and the system's web view, which would show it, doesn't start.
    NoWebView,
    /// The new part doesn't fit where the old one was.
    NoFit,
    /// The part it was for isn't on the page any more.
    PartGone,
    /// It's more than an agent is given to change alone.
    PartTooLarge,
    /// The words speak of something that's there, and nothing says where.
    WhichOne,
    /// The real page it's about couldn't be seen.
    NotSeen,
    /// The real page is behind a sign-in.
    Behind,
    /// Nothing is wrong: the first of several pages is there to be looked at, and `said` are the
    /// others.
    First,
    /// Nor here: all that one request makes is made, and `said` are the pages that are left.
    More,
    #[default]
    #[serde(other)]
    Other,
}

impl Fault {
    /// It's a step on the way, and not something that went wrong.
    pub fn waits(self) -> bool {
        matches!(self, Fault::First | Fault::More)
    }
}

impl Why {
    pub fn of(fault: Fault) -> Why {
        Why {
            fault,
            said: Said::default(),
        }
    }

    pub fn said(fault: Fault, said: impl Into<Said>) -> Why {
        Why {
            fault,
            said: said.into(),
        }
    }
}

impl From<Said> for Why {
    fn from(said: Said) -> Why {
        Why::said(Fault::Other, said)
    }
}

impl From<&str> for Why {
    fn from(said: &str) -> Why {
        Why::said(Fault::Other, said)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum What {
    Change,
    Improve,
    /// Pages that weren't there, asked for in words.
    New,
    /// The versions with this number (`work::Take::set`).
    Versions(u32),
    /// Handed over, to be built.
    Build,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum How {
    Made,
    Stopped,
    Failed,
}

impl Chat {
    /// The frames of the requests of the kind `what` that nobody saw to their end.
    pub fn cut_off(&self, what: What) -> std::collections::HashSet<String> {
        let open = self.notes.iter().filter(|n| n.ended.is_none());
        let these = open.filter(|n| n.what == what);
        these.filter_map(|n| n.frames.last().cloned()).collect()
    }

    /// The chat of the board in `dir`. One that can't be read is begun anew: what's on the board
    /// doesn't hang on it.
    pub fn open(dir: &Path) -> Chat {
        let read = std::fs::read(dir.join(CHAT_FILE)).ok();
        read.and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    /// Whole or not at all, as the board is.
    pub fn save(&self, dir: &Path) -> anyhow::Result<()> {
        let new = dir.join("chat.json.new");
        super::write_out(&new, &serde_json::to_vec_pretty(self)?)?;
        crate::durable::rename(&new, &dir.join(CHAT_FILE))?;
        Ok(())
    }

    pub fn note(&mut self, id: &str) -> Option<&mut Note> {
        self.notes.iter_mut().find(|n| n.id == id)
    }

    /// The note that says `item`, when it's something that was asked.
    pub fn asking(&self, item: &str) -> Option<&Note> {
        let says = |n: &&Note| n.asked.iter().any(|a| a == item);
        self.notes.iter().rev().find(says)
    }

    /// The note whose answer ends with `item`.
    pub fn ending(&self, item: &str) -> Option<&Note> {
        let ends = |n: &&Note| n.ended.as_ref().is_some_and(|(_, end)| end == item);
        self.notes.iter().rev().find(ends)
    }

    /// The last request for the frame `id`.
    pub fn last_for(&self, id: &str) -> Option<&Note> {
        let of = |n: &&Note| n.frames.iter().any(|f| f == id);
        self.notes.iter().rev().find(of)
    }

    /// The last request for the frame `id` that isn't done.
    pub fn left_on(&self, id: &str) -> Option<(&Note, &Left)> {
        let of = self
            .notes
            .iter()
            .rev()
            .filter(|n| n.frames.iter().any(|f| f == id));
        of.filter_map(|n| Some((n, n.left.as_ref()?))).next()
    }

    /// How long the page of the frame `id` took to draw, when that's what was done last for it.
    pub fn drawn_in(&self, id: &str) -> Option<u32> {
        let note = self.last_for(id)?;
        let made = matches!(note.ended, Some((How::Made, _))) && note.what == What::New;
        note.took.filter(|_| made)
    }

    /// Another part of the frame `id` is asked about: one that couldn't be changed is over.
    pub fn part_anew(&mut self, id: &str) {
        let over = |l: &Left| {
            let fault = l.wrong.as_ref().map(|w| w.fault);
            matches!(
                fault,
                Some(Fault::NoFit | Fault::PartGone | Fault::PartTooLarge)
            )
        };
        for note in &mut self.notes {
            if note.frames.iter().any(|f| f == id) && note.left.as_ref().is_some_and(over) {
                note.left = None;
            }
        }
    }

    /// The same is asked for anew on the frame `id`: what was left of it before is over.
    pub fn asked_anew(&mut self, id: &str, ask: &Ask) {
        let same = |l: &Left| std::mem::discriminant(&l.ask) == std::mem::discriminant(ask);
        for note in &mut self.notes {
            if note.frames.iter().any(|f| f == id) && note.left.as_ref().is_some_and(same) {
                note.left = None;
            }
        }
    }

    /// The frame `was` has the id `to` from now on. Whether anything here was about it.
    pub fn renamed(&mut self, was: &str, to: &str) -> bool {
        let mut any = false;
        for note in &mut self.notes {
            if note.frames.iter().any(|f| f == was) && !note.frames.iter().any(|f| f == to) {
                note.frames.push(to.to_string());
                any = true;
            }
        }
        any
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::designs::tests::temp;

    fn note(id: &str, frame: &str, asked: &str) -> Note {
        Note {
            id: id.into(),
            what: What::Change,
            frames: vec![frame.into()],
            name: "Home".into(),
            asked: vec![asked.into()],
            worker: None,
            ended: None,
            took: None,
            left: None,
        }
    }

    #[test]
    fn a_request_is_found_by_its_frame_whatever_id_that_has_by_now() {
        let mut chat = Chat::default();
        chat.notes.push(note("1", "a", "i1"));
        assert!(chat.renamed("a", "b"));
        chat.notes.push(note("2", "b", "i2"));
        assert!(chat.renamed("b", "c"));
        assert!(!chat.renamed("x", "y"));
        assert_eq!(chat.last_for("c").unwrap().id, "2");
        // Undone, the frame has its old id again: only the first was about that.
        assert_eq!(chat.last_for("a").unwrap().id, "1");
        assert_eq!(chat.asking("i1").unwrap().frames, ["a", "b", "c"]);
        assert!(chat.ending("i1").is_none());
    }

    #[test]
    fn its_chat_is_kept_beside_the_board_and_a_broken_one_is_begun_anew() {
        let dir = temp();
        assert_eq!(Chat::open(dir.path()), Chat::default());
        let mut chat = Chat {
            thread: Some("t".into()),
            notes: vec![note("1", "a", "i1")],
        };
        chat.note("1").unwrap().what = What::Versions(2);
        chat.note("1").unwrap().ended = Some((How::Made, "i2".into()));
        chat.save(dir.path()).unwrap();
        assert_eq!(Chat::open(dir.path()), chat);
        std::fs::write(dir.path().join(CHAT_FILE), "{").unwrap();
        assert_eq!(Chat::open(dir.path()), Chat::default());
    }

    #[test]
    fn a_reason_a_later_trek_knows_is_still_a_reason() {
        let read = |s: &str| serde_json::from_str::<Why>(s).unwrap();
        let why = Why::said(Fault::NoModel, "Pick a model first");
        assert_eq!(read(&serde_json::to_string(&why).unwrap()), why);
        let later = read(r#"{"fault": "moon_in_the_way", "said": "It’s dark."}"#);
        assert_eq!(later, Why::from("It’s dark."));
    }

    #[test]
    fn a_reason_is_saved_as_an_earlier_trek_reads_it() {
        let why = Why::said(Fault::Other, trek_i18n::said!("designs-new-page"));
        assert_eq!(
            serde_json::to_value(&why).unwrap(),
            serde_json::json!({"fault": "other", "said": "New page"})
        );
    }

    #[test]
    fn a_page_says_how_long_it_took_until_something_else_is_done_to_it() {
        let mut chat = Chat::default();
        let mut drawn = note("1", "a", "i1");
        (drawn.what, drawn.took) = (What::New, Some(210));
        chat.notes.push(drawn);
        assert_eq!(chat.drawn_in("a"), None, "it isn't done");
        chat.note("1").unwrap().ended = Some((How::Made, "i2".into()));
        assert_eq!(chat.drawn_in("a"), Some(210));
        chat.notes.push(note("2", "a", "i3"));
        assert_eq!(chat.drawn_in("a"), None);
    }

    #[test]
    fn what_isnt_done_is_there_until_its_done_or_asked_for_anew() {
        let dir = temp();
        let left = |ask| Left {
            ask,
            on: vec![],
            with: vec!["/a/picture.png".into()],
            set: 1,
            here: Default::default(),
            came: false,
            unseen: false,
            plan: String::new(),
            wrong: None,
        };
        let mut chat = Chat::default();
        for (id, ask) in [("1", Ask::Change("Larger".into())), ("2", Ask::Improve)] {
            let mut n = note(id, "a", id);
            n.left = Some(left(ask));
            chat.notes.push(n);
        }
        chat.save(dir.path()).unwrap();
        let mut chat = Chat::open(dir.path());
        chat.renamed("a", "b");
        assert_eq!(chat.left_on("b").unwrap().0.id, "2");
        chat.asked_anew("b", &Ask::Improve);
        let (n, l) = chat.left_on("b").unwrap();
        assert_eq!(
            (n.id.as_str(), &l.ask),
            ("1", &Ask::Change("Larger".into()))
        );
        assert_eq!(l.with, [PathBuf::from("/a/picture.png")]);
        chat.note("1").unwrap().left = None;
        assert!(chat.left_on("b").is_none());
    }
}
