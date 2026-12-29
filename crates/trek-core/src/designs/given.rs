//! Files the person attached to what they said of a design. They stand in its words as `@path`:
//! the board shows their names, and an agent gets copies of them in its own folder. It has asked
//! for nothing outside that, so it needn't ask to read what it was given.

use std::path::{Path, PathBuf};

/// Where the copies are, in an agent's folder.
pub const GIVEN: &str = "given";
/// Larger ones stay where they are, and the agent asks.
const MOST: u64 = 64 << 20;

/// The file a mention names by its whole path, if it does.
fn at(raw: &str) -> Option<PathBuf> {
    let path = match raw.strip_prefix("~/") {
        Some(rest) => crate::paths::home().join(rest),
        None => PathBuf::from(raw),
    };
    (path.is_absolute() && path.file_name().is_some()).then_some(path)
}

/// The files `words` name by their whole path: each as it stands there, and the file.
fn named(words: &str) -> Vec<(String, PathBuf)> {
    let mut out: Vec<(String, PathBuf)> = vec![];
    for raw in crate::media::mention_words(words) {
        let quoted = format!("@\"{raw}\"");
        // What a sentence puts after a file isn't its name, as in `rewrite_mentions`.
        let (stands, raw) = match words.contains(&quoted) {
            true => (quoted, raw),
            false => {
                let raw = raw.trim_end_matches([',', '.', ';', ':', ')', '!', '?']);
                (format!("@{raw}"), raw)
            }
        };
        let Some(path) = at(raw) else { continue };
        let known = out.iter().any(|(s, _)| *s == stands);
        if !known {
            out.push((stands, path));
        }
    }
    // One path may be the beginning of another.
    out.sort_by_key(|(stands, _)| std::cmp::Reverse(stands.len()));
    out
}

fn name(path: &Path) -> String {
    let name = path.file_name().unwrap_or_default();
    name.to_string_lossy().into_owned()
}

/// `words` without the files: what's said.
pub fn said(words: &str) -> String {
    let mut out = words.to_string();
    for (stands, _) in named(words) {
        out = out.replace(&stands, "");
    }
    out.trim().to_string()
}

/// The names of the files, as they're shown under what's said: not where they are.
pub fn names(words: &str) -> Vec<String> {
    let mut all = named(words);
    // As they were named.
    all.sort_by_key(|(stands, _)| words.find(stands.as_str()));
    all.into_iter().map(|(_, path)| name(&path)).collect()
}

/// `told` for an agent that works in the folder `of`, with copies there of the files it names.
/// Only of those the person named, in `words`: what an agent is told has names of pages and parts
/// in it too, which others gave them. One that can't be copied stands as it did.
pub fn lend(of: &Path, told: &str, words: &str) -> String {
    let theirs: Vec<PathBuf> = named(words).into_iter().map(|(_, path)| path).collect();
    let mut n = 0;
    crate::media::rewrite_mentions(told, |raw| {
        let path = at(raw).filter(|p| theirs.contains(p))?;
        let small = std::fs::metadata(&path).is_ok_and(|m| m.is_file() && m.len() <= MOST);
        let bytes = small.then(|| std::fs::read(&path).ok()).flatten()?;
        let stem = path.file_stem()?.to_string_lossy().into_owned();
        // What came in before, with an earlier message, stays.
        let file = loop {
            n += 1;
            let file = format!("{GIVEN}/{n}-{}", super::letters(&stem));
            let end = path
                .extension()
                .map(|e| super::letters(&e.to_string_lossy()));
            let file = end.map_or(file.clone(), |e| format!("{file}.{e}"));
            if std::fs::symlink_metadata(of.join(&file)).is_err() {
                break file;
            }
        };
        super::put(of, &file, &bytes).ok().map(|()| file)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::designs::tests::temp;
    use crate::media::mention_of;

    #[test]
    fn a_file_is_shown_by_its_name_and_lent_as_a_copy() {
        let (theirs, of) = (temp(), temp());
        let at = theirs.path().join("Site Audit acme.example.pdf");
        std::fs::write(&at, b"%PDF- advice").unwrap();
        let gone = theirs.path().join("gone.txt");
        let (a, b) = (
            mention_of(&at.to_string_lossy()),
            mention_of(&gone.to_string_lossy()),
        );
        let words = format!("redesign each page {a} {b} ");
        assert_eq!(said(&words), "redesign each page");
        assert_eq!(names(&words), ["Site Audit acme.example.pdf", "gone.txt"]);
        let lent = lend(of.path(), &words, &words);
        let copy = lent.split(' ').find_map(|w| w.strip_prefix('@')).unwrap();
        assert!(copy.starts_with(GIVEN) && copy.ends_with(".pdf"), "{lent}");
        assert_eq!(
            std::fs::read(of.path().join(copy)).unwrap(),
            b"%PDF- advice"
        );
        assert!(lent.contains(&b), "what can't be copied stays: {lent}");
        assert_ne!(
            lend(of.path(), &a, &a),
            lent,
            "one that came before isn't written over"
        );
        // A sentence goes on after it.
        let plain = of.path().join("brief.pdf");
        std::fs::write(&plain, b"%PDF- brief").unwrap();
        let words = format!("Read @{}, then draw", plain.display());
        assert_eq!(names(&words), ["brief.pdf"]);
        let lent = lend(of.path(), &words, &words);
        assert!(
            lent.contains("brief.pdf, then draw") && lent.contains(GIVEN),
            "{lent}"
        );
        let named = format!("Change the part {a}: larger");
        assert_eq!(
            lend(of.path(), &named, "larger"),
            named,
            "a part's name brings nothing in"
        );
        // An address with an @ in it, and somebody's name, are only words.
        for plain in ["write to a@example.com", "ask @sam", "like @media/x.css"] {
            assert_eq!((said(plain).as_str(), names(plain)), (plain, vec![]));
            assert_eq!(lend(of.path(), plain, plain), plain);
        }
    }
}
