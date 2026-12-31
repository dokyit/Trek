//! What each of Trek's bots remembers, kept on this computer only (`bots/memory/<id>.json` in
//! Trek's data folder; never synced, sent or backed up anywhere by Trek).
//!
//! A bot learns by writing a line that starts with `Remember:` in an answer; Trek keeps the rest
//! of the line (`learned`). Its memory is given to it at the start of each of its threads
//! (`brief`), compactly: pinned notes first, then the newest, within [`BRIEF_CHARS`]. Because
//! it's Trek's record, not the agent's, it survives restarts and switching agents or models.
//! The user reviews, pins, edits and forgets notes in the bot's settings.

use crate::unread_file;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// The most notes a bot keeps; the oldest unpinned go first.
pub const MOST_NOTES: usize = 200;
/// The longest a note is kept, in characters.
pub const NOTE_CHARS: usize = 400;
/// The most of its memory a bot is given at a thread's start, in characters.
pub const BRIEF_CHARS: usize = 2000;

/// The word an answer's line starts with for the bot to remember the rest.
pub const MARK: &str = "Remember:";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Note {
    pub id: String,
    pub text: String,
    /// Kept first in what the bot is given, and never dropped for room.
    #[serde(default)]
    pub pinned: bool,
    /// When it was learned or last changed, in ms.
    pub at: i64,
    /// The thread it was learned in (none: the user wrote it).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thread: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Memory {
    #[serde(default)]
    pub notes: Vec<Note>,
}

fn clean(text: &str) -> Option<String> {
    let one: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let one = crate::scrub::redact_secrets(&one);
    let mut one: String = one.chars().take(NOTE_CHARS).collect();
    one = one.trim().trim_end_matches(['.', ' ']).to_string();
    (!one.is_empty()).then_some(one)
}

/// Whether nothing would be kept of `text` as a note.
pub fn is_nothing(text: &str) -> bool {
    clean(text).is_none()
}

impl Memory {
    /// Add a note (said the same way already: it's refreshed, not doubled). Returns whether
    /// anything new was kept.
    pub fn add(&mut self, text: &str, thread: Option<&str>) -> bool {
        let Some(text) = clean(text) else {
            return false;
        };
        let now = crate::store::now_ms();
        if let Some(n) = self
            .notes
            .iter_mut()
            .find(|n| n.text.eq_ignore_ascii_case(&text))
        {
            n.at = now;
            return false;
        }
        self.notes.push(Note {
            id: uuid::Uuid::new_v4().simple().to_string(),
            text,
            pinned: false,
            at: now,
            thread: thread.map(str::to_string),
        });
        // One for one: a list that `come_home` made longer loses no more than that.
        if self.notes.len() > MOST_NOTES
            && let Some(oldest) = (self.notes.iter().enumerate())
                .filter(|(_, n)| !n.pinned)
                .min_by_key(|(_, n)| n.at)
                .map(|(i, _)| i)
        {
            self.notes.remove(oldest);
        }
        true
    }

    /// The notes' texts, as the screen lists them: what goes along to another computer.
    pub fn texts(&self) -> Vec<String> {
        self.ordered().iter().map(|n| n.text.clone()).collect()
    }

    /// Take in the notes a bot has on the computer that ran its schedule, newest first. `same`:
    /// those here are still the ones that went there, so these take their place, in their order.
    /// A pinned one stays all the same: that computer didn't know it was, and may have dropped it
    /// for room. If not `same`, both are kept, those from there below, however many that makes.
    pub fn come_home(&mut self, theirs: &[String], same: bool) {
        let mut texts: Vec<String> = vec![];
        for text in theirs.iter().filter_map(|t| clean(t)) {
            if !texts.iter().any(|t| t.eq_ignore_ascii_case(&text)) {
                texts.push(text);
            }
        }
        let now = crate::store::now_ms();
        let top = match same {
            true => now,
            false => (self.notes.iter().map(|n| n.at).min()).unwrap_or(now) - 1,
        };
        let mut old = std::mem::take(&mut self.notes);
        let mut new = vec![];
        for (n, text) in texts.into_iter().enumerate() {
            match old.iter().position(|o| o.text.eq_ignore_ascii_case(&text)) {
                Some(at) => new.push(old.remove(at)),
                None => new.push(Note {
                    id: uuid::Uuid::new_v4().simple().to_string(),
                    text,
                    pinned: false,
                    at: top - n as i64,
                    thread: None,
                }),
            }
        }
        if same {
            // One that was said again there is newer than those it now comes before.
            let mut below = i64::MIN;
            for n in new.iter_mut().rev().filter(|n| !n.pinned) {
                n.at = n.at.max(below);
                below = n.at + 1;
            }
            new.extend(old.into_iter().filter(|n| n.pinned));
        } else {
            old.append(&mut new);
            new = old;
        }
        self.notes = new;
    }

    pub fn pin(&mut self, id: &str, pinned: bool) {
        if let Some(n) = self.notes.iter_mut().find(|n| n.id == id) {
            n.pinned = pinned;
        }
    }

    pub fn edit(&mut self, id: &str, text: &str) -> bool {
        let Some(text) = clean(text) else {
            return false;
        };
        match self.notes.iter_mut().find(|n| n.id == id) {
            Some(n) => {
                n.text = text;
                n.at = crate::store::now_ms();
                true
            }
            None => false,
        }
    }

    pub fn forget(&mut self, id: &str) {
        self.notes.retain(|n| n.id != id);
    }

    /// Pinned first, then newest first: as the screen lists them.
    pub fn ordered(&self) -> Vec<&Note> {
        let mut v: Vec<&Note> = self.notes.iter().collect();
        v.sort_by_key(|n| (!n.pinned, std::cmp::Reverse(n.at)));
        v
    }

    /// What the bot is given at the start of a thread: pinned notes, then the newest, one per
    /// line, within `BRIEF_CHARS`. Empty when it remembers nothing.
    pub fn brief(&self) -> String {
        let mut out = String::new();
        let mut left = BRIEF_CHARS;
        let mut skipped = 0;
        for n in self.ordered() {
            let line = format!("- {}\n", n.text);
            if line.len() > left {
                skipped += 1;
                continue;
            }
            left -= line.len();
            out.push_str(&line);
        }
        if out.is_empty() {
            return out;
        }
        let mut head = String::from("What you remember from earlier work (kept by Trek):\n");
        head.push_str(&out);
        if skipped > 0 {
            head.push_str(&format!("({skipped} older notes left out for room.)\n"));
        }
        head
    }
}

/// The notes an answer asks to keep: each line starting with `Remember:` (after any list mark
/// or emphasis), the rest of it.
pub fn learned(answer: &str) -> Vec<String> {
    answer
        .lines()
        .filter_map(|l| {
            let l = l
                .trim()
                .trim_start_matches(['-', '*', '•', '>', ' '])
                .trim_start_matches("**")
                .trim();
            let rest = l
                .get(..MARK.len())
                .filter(|h| h.eq_ignore_ascii_case(MARK))
                .map(|_| &l[MARK.len()..])?;
            let rest = rest.trim_start_matches("**").trim();
            (!rest.is_empty()).then(|| rest.to_string())
        })
        .collect()
}

/// What a bot is told about remembering, in its threads' first message.
pub const HOW: &str = "To remember something for later threads (a preference of the user's, a fact about \
                       the work), write a line starting with \"Remember:\" in your answer. Trek keeps it \
                       on this computer and gives it to you next time.";

/// Which notes these are, whatever their order: whether two computers have the same.
pub fn digest(texts: &[String]) -> String {
    use sha2::Digest as _;
    let mut texts: Vec<&[u8]> = texts.iter().map(|t| t.as_bytes()).collect();
    texts.sort_unstable();
    let mut all = sha2::Sha256::new();
    for t in texts {
        all.update((t.len() as u64).to_le_bytes());
        all.update(t);
    }
    hex::encode(all.finalize())
}

fn dir() -> PathBuf {
    super::store::dir().join("memory")
}

fn path(id: &str) -> PathBuf {
    let safe: String = id.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    dir().join(format!("{safe}.json"))
}

/// What bot `id` remembers. Where some of it can't be read, the rest is here, and the file as it was
/// is kept beside this one, as the next save writes over it.
pub fn load(id: &str) -> Memory {
    load_from(&path(id))
}

fn load_from(path: &Path) -> Memory {
    let notes = unread_file::read_list(path, Some("notes"), super::store::YOURS);
    // No save leaves an empty file, whatever was forgotten: what was in it is lost. After it's read,
    // which takes it for one that's whole: it isn't, also where no copy can be kept.
    if std::fs::metadata(path).is_ok_and(|m| m.len() == 0) {
        unread_file::keep(path, &[], super::store::YOURS);
    }
    Memory { notes }
}

/// Keep it, on the disk when this returns: another computer that has the bot's notes too goes by
/// what's here.
pub fn save(id: &str, memory: &Memory) -> std::io::Result<()> {
    super::store::write(&path(id), &serde_json::to_vec_pretty(memory)?, true)
}

/// Whether all of what bot `id` learned could be read, always: notes that are missing were
/// forgotten then, not lost.
pub fn whole(id: &str) -> bool {
    unread_file::whole(&path(id))
}

/// Whether there's a file of what bot `id` learned, if only of nothing: forgetting the last note
/// leaves one.
pub fn is_kept(id: &str) -> bool {
    path(id).exists()
}

/// Forget all bot `id` learned. Only once the bot is gone for certain: one that's back after Trek
/// stopped has its notes.
pub fn remove(id: &str) {
    let _ = std::fs::remove_file(path(id));
    unread_file::forget(&path(id));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_says_what_to_remember_on_lines_of_their_own() {
        let a = "Done.\nRemember: the user wants notes under 200 words.\n- **Remember:** releases go out on Thursdays\nI'll remember that later.\nremember: lower case too";
        assert_eq!(
            learned(a),
            [
                "the user wants notes under 200 words.",
                "releases go out on Thursdays",
                "lower case too"
            ]
        );
        assert!(learned("Remember:").is_empty());
    }

    #[test]
    fn the_same_note_isnt_kept_twice_and_pinned_ones_stay() {
        let mut m = Memory::default();
        assert!(m.add("Releases go out on Thursdays.", Some("t")));
        assert!(!m.add("releases go out on thursdays", None));
        assert_eq!(m.notes.len(), 1);
        let id = m.notes[0].id.clone();
        m.pin(&id, true);
        for i in 0..MOST_NOTES + 5 {
            m.add(&format!("note {i}"), None);
        }
        assert_eq!(m.notes.len(), MOST_NOTES);
        assert!(m.notes.iter().any(|n| n.id == id));
    }

    #[test]
    fn notes_from_the_other_computer_take_their_place_or_go_below() {
        let list = |t: &[&str]| t.iter().map(|t| t.to_string()).collect::<Vec<_>>();
        let mut m = Memory::default();
        m.add("tabs, not spaces", Some("t"));
        m.add("releases go out on Thursdays", None);
        m.pin(&m.notes[0].id.clone(), true);
        let was = m.clone();
        let went = digest(&m.texts());
        assert_eq!(
            went,
            digest(&list(&["releases go out on Thursdays", "tabs, not spaces"]))
        );

        // Nothing changed here: what was learned there comes first, what was forgotten there goes.
        m.come_home(&list(&["the tests are slow", "Tabs, not spaces"]), true);
        assert_eq!(m.texts(), ["tabs, not spaces", "the tests are slow"]);
        assert_eq!(
            m.notes[1], was.notes[0],
            "still pinned, and from its thread"
        );

        // Something did: nothing is dropped, and theirs is below, also a second time.
        let mut m = was.clone();
        m.add("the owner is on holiday", None);
        assert_ne!(went, digest(&m.texts()));
        for _ in 0..2 {
            m.come_home(&list(&["the tests are slow", "tabs, not spaces"]), false);
            assert_eq!(m.notes.len(), 4);
            assert_eq!(m.texts()[3], "the tests are slow");
        }

        // Two full lists are both kept, and a later note costs one, not all that are over.
        let full = |of: &str| {
            (0..MOST_NOTES)
                .map(|i| format!("{of} {i}"))
                .collect::<Vec<_>>()
        };
        let mut m = Memory::default();
        for text in full("here") {
            m.add(&text, None);
        }
        m.come_home(&full("there"), false);
        assert_eq!(m.notes.len(), 2 * MOST_NOTES);
        m.add("one more", None);
        assert_eq!(m.notes.len(), 2 * MOST_NOTES);
    }

    #[test]
    fn pinned_notes_stay_and_the_other_computers_order_holds() {
        let list = |t: &[&str]| t.iter().map(|t| t.to_string()).collect::<Vec<_>>();
        let mut m = Memory::default();
        for (at, text) in ["pinned", "a", "b"].into_iter().enumerate() {
            m.add(text, None);
            m.notes[at].at = at as i64;
        }
        m.pin(&m.notes[0].id.clone(), true);
        // It learned one there, and was told "a" again. The pinned one was dropped for room.
        for _ in 0..2 {
            m.come_home(&list(&["a", "c", "b"]), true);
            assert_eq!(m.texts(), ["pinned", "a", "c", "b"]);
        }
        // All forgotten there.
        m.come_home(&[], true);
        assert_eq!(m.texts(), ["pinned"]);
    }

    #[test]
    fn the_brief_puts_pinned_first_and_fits_its_room() {
        let mut m = Memory::default();
        assert_eq!(m.brief(), "");
        m.add("old fact", None);
        m.add("pinned fact", None);
        let id = m.notes[1].id.clone();
        m.pin(&id, true);
        let b = m.brief();
        assert!(b.find("pinned fact").unwrap() < b.find("old fact").unwrap());
        for i in 0..100 {
            m.add(
                &format!("a longer fact about the project, number {i}"),
                None,
            );
        }
        let b = m.brief();
        assert!(b.len() <= BRIEF_CHARS + 120);
        assert!(b.contains("pinned fact") && b.contains("left out for room"));
    }

    #[test]
    fn notes_are_edited_forgotten_and_cut_to_size() {
        let mut m = Memory::default();
        m.add(&"x".repeat(NOTE_CHARS * 2), None);
        assert_eq!(m.notes[0].text.chars().count(), NOTE_CHARS);
        let id = m.notes[0].id.clone();
        assert!(m.edit(&id, "  short  now "));
        assert_eq!(m.notes[0].text, "short now");
        assert!(!m.edit(&id, "   "));
        m.forget(&id);
        assert!(m.notes.is_empty());
    }

    /// A note that can't be read costs that note, and the file as it was is still there once the
    /// bot has learned something more.
    #[test]
    fn a_damaged_memory_keeps_the_other_notes_and_the_file() {
        let dir = std::env::temp_dir().join(format!("trek-memory-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("b.json");
        let mut m = Memory::default();
        for text in ["one", "two", "three"] {
            m.add(text, None);
        }
        assert!(unread_file::whole(&path));
        let whole = serde_json::to_string_pretty(&m).unwrap();
        let odd = whole.replace("\"two\"", "2");
        let cut = &whole[..whole.find("three").unwrap()];
        for (n, damaged, left) in [
            (0, odd.as_str(), vec!["one", "three"]),
            (1, cut, vec!["one", "two"]),
        ] {
            std::fs::write(&path, damaged).unwrap();
            let mut read = load_from(&path);
            let texts: Vec<&str> = read.notes.iter().map(|n| n.text.as_str()).collect();
            assert_eq!(texts, left);
            assert!(!unread_file::whole(&path));
            read.add("four", None);
            std::fs::write(&path, serde_json::to_vec(&read).unwrap()).unwrap();
            assert_eq!(load_from(&path), read);
            let kept = std::fs::read_to_string(unread_file::kept_path(&path, n)).unwrap();
            assert_eq!(kept, damaged);
            assert!(!unread_file::whole(&path), "still not all of them");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Losing power can leave a file with nothing in it. That isn't what forgetting leaves, also
    /// once the bot has learned something more.
    #[test]
    fn an_empty_file_isnt_one_whose_notes_were_forgotten() {
        let dir = std::env::temp_dir().join(format!("trek-memory-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("b.json");
        let write = |m: &Memory| {
            super::super::store::write(&path, &serde_json::to_vec(m).unwrap(), true).unwrap()
        };
        let mut m = Memory::default();
        m.add("one", None);
        let id = m.notes[0].id.clone();
        m.forget(&id);
        write(&m);
        assert_eq!(load_from(&path), m);
        assert!(unread_file::whole(&path), "forgotten, and known to be");

        std::fs::write(&path, "").unwrap();
        let mut read = load_from(&path);
        assert!(read.notes.is_empty());
        assert!(!unread_file::whole(&path));
        read.add("two", None);
        write(&read);
        assert_eq!(load_from(&path), read);
        assert!(!unread_file::whole(&path), "still not all of them");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn an_empty_file_no_copy_can_be_kept_of_isnt_whole() {
        use std::os::unix::fs::PermissionsExt as _;
        let dir = std::env::temp_dir().join(format!("trek-memory-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let mode = |m| std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(m)).unwrap();
        let path = dir.join("b.json");
        std::fs::write(&path, "").unwrap();
        mode(0o500);
        for _ in 0..2 {
            assert!(load_from(&path).notes.is_empty());
            assert!(!unread_file::whole(&path));
        }
        mode(0o700);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_memory_path_never_leaves_its_folder() {
        assert!(path("../../x").starts_with(dir()));
    }
}
