//! What each of Trek's bots remembers, kept on this computer only (`bots/memory/<id>.json` in
//! Trek's data folder; never synced, sent or backed up anywhere by Trek).
//!
//! A bot learns by writing a line that starts with `Remember:` in an answer; Trek keeps the rest
//! of the line (`learned`). Its memory is given to it at the start of each of its threads
//! (`brief`), compactly: pinned notes first, then the newest, within [`BRIEF_CHARS`]. Because
//! it's Trek's record, not the agent's, it survives restarts and switching agents or models.
//! The user reviews, pins, edits and forgets notes in the bot's settings.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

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
        self.trim();
        true
    }

    fn trim(&mut self) {
        while self.notes.len() > MOST_NOTES {
            let Some(oldest) = self
                .notes
                .iter()
                .enumerate()
                .filter(|(_, n)| !n.pinned)
                .min_by_key(|(_, n)| n.at)
                .map(|(i, _)| i)
            else {
                break;
            };
            self.notes.remove(oldest);
        }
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

fn dir() -> PathBuf {
    super::store::dir().join("memory")
}

fn path(id: &str) -> PathBuf {
    let safe: String = id.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    dir().join(format!("{safe}.json"))
}

pub fn load(id: &str) -> Memory {
    std::fs::read(path(id))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

pub fn save(id: &str, memory: &Memory) -> std::io::Result<()> {
    let p = path(id);
    if let Some(parent) = p.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = p.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(memory)?)?;
    std::fs::rename(&tmp, p)
}

pub fn remove(id: &str) {
    let _ = std::fs::remove_file(path(id));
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

    #[test]
    fn a_memory_path_never_leaves_its_folder() {
        assert!(path("../../x").starts_with(dir()));
    }
}
