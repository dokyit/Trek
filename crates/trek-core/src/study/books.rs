//! Books: a course the tutor writes for the learner, kept in the study folder as
//! `books/<slug>/book.md` (a `# Title`, a paragraph about it, and `## Chapters` listing
//! `1. [Chapter title](01-chapter-slug.md)`) with a Markdown file per chapter beside it. Chapters
//! may hold question cards (`trek-study`), figures (`trek-viz`, `trek-html`) and cue cards
//! (`trek-cards`). Trek keeps the learner's place in `progress.json`.

use serde::{Deserialize, Serialize};
use std::path::{Component, Path, PathBuf};

/// The fence of a chapter's cue cards: a JSON list of `{"q": …, "a": …}`.
pub const CARDS_FENCE: &str = "trek-cards";

/// A chapter as the book lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chapter {
    pub title: String,
    /// Its file, relative to the book's folder: `01-attention.md`. Empty when the book names a
    /// chapter it hasn't written yet.
    pub file: String,
    pub path: PathBuf,
    /// Whether the file is there yet.
    pub exists: bool,
    /// Whether the learner has marked it read.
    pub read: bool,
}

/// A book in the study folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Book {
    pub dir: PathBuf,
    pub slug: String,
    pub title: String,
    pub description: String,
    pub chapters: Vec<Chapter>,
    /// When anything in its folder last changed (ms since the epoch).
    pub updated_ms: i64,
}

/// The books' folder in the study folder `dir`.
pub fn books_dir(dir: &Path) -> PathBuf {
    dir.join("books")
}

/// Every book in the study folder `dir`, the most recently changed first.
pub fn books(dir: &Path) -> Vec<Book> {
    let Ok(entries) = std::fs::read_dir(books_dir(dir)) else {
        return vec![];
    };
    let mut out: Vec<Book> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .filter_map(|p| read(&p))
        .collect();
    out.sort_by(|a, b| {
        b.updated_ms
            .cmp(&a.updated_ms)
            .then_with(|| a.title.cmp(&b.title))
    });
    out
}

/// The book in `book_dir`; None when it has no `book.md`.
pub fn read(book_dir: &Path) -> Option<Book> {
    let text = std::fs::read_to_string(book_dir.join("book.md")).ok()?;
    let slug = book_dir.file_name()?.to_string_lossy().into_owned();
    let progress = load(book_dir);

    let mut title = None;
    let mut description: Vec<String> = vec![];
    let mut described = false;
    let mut in_chapters = false;
    let mut listed: Vec<(String, String)> = vec![];
    let mut fenced = false;
    for line in text.trim_start_matches('\u{feff}').lines() {
        let line = line.trim();
        if line.starts_with("```") || line.starts_with("~~~") {
            fenced = !fenced;
            continue;
        }
        if fenced {
            continue;
        }
        if let Some(h) = line.strip_prefix("# ")
            && title.is_none()
        {
            title = Some(h.trim().to_string());
            continue;
        }
        if let Some(h) = line.strip_prefix("## ") {
            in_chapters = h
                .trim()
                .trim_end_matches(':')
                .eq_ignore_ascii_case("chapters")
                || h.trim().eq_ignore_ascii_case("contents");
            described |= !description.is_empty();
            continue;
        }
        if line.starts_with('#') {
            described |= !description.is_empty();
            continue;
        }
        if in_chapters {
            if let Some(item) = list_item(line) {
                listed.push(chapter_line(item));
            }
            continue;
        }
        if described || line.starts_with("<!--") {
            continue;
        }
        if line.is_empty() {
            described |= !description.is_empty();
        } else if title.is_some() {
            description.push(line.to_string());
        }
    }

    // No chapter list: the Markdown files beside `book.md`, in name order.
    if listed.is_empty() {
        let mut files: Vec<String> = std::fs::read_dir(book_dir)
            .map(|d| {
                d.flatten()
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .filter(|n| {
                        n.to_ascii_lowercase().ends_with(".md")
                            && !n.eq_ignore_ascii_case("book.md")
                            && !n.starts_with('.')
                    })
                    .collect()
            })
            .unwrap_or_default();
        files.sort();
        for file in files {
            let title = std::fs::read_to_string(book_dir.join(&file))
                .ok()
                .and_then(|t| {
                    t.lines()
                        .find_map(|l| l.trim().strip_prefix("# ").map(|h| h.trim().to_string()))
                })
                .filter(|t| !t.is_empty())
                .unwrap_or_else(|| words_of_file(&file));
            listed.push((title, file));
        }
    }

    let chapters = listed
        .into_iter()
        .filter_map(|(title, file)| {
            if file.is_empty() {
                return Some(Chapter {
                    title,
                    file,
                    path: book_dir.to_path_buf(),
                    exists: false,
                    read: false,
                });
            }
            let path = inside(book_dir, &file)?;
            let title = if title.is_empty() {
                words_of_file(&file)
            } else {
                title
            };
            Some(Chapter {
                exists: path.is_file(),
                read: progress.read.contains(&file),
                title,
                file,
                path,
            })
        })
        .collect();

    let updated_ms = std::fs::read_dir(book_dir)
        .map(|d| {
            d.flatten()
                .map(|e| super::graph::modified_ms(&e.path()))
                .max()
                .unwrap_or(0)
        })
        .unwrap_or(0);
    Some(Book {
        dir: book_dir.to_path_buf(),
        title: title
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| slug.replace(['-', '_'], " ")),
        slug,
        description: description.join(" "),
        chapters,
        updated_ms,
    })
}

/// `1. x`, `- x`, `* x`.
fn list_item(line: &str) -> Option<&str> {
    if let Some(rest) = ["- ", "* ", "+ "].iter().find_map(|b| line.strip_prefix(b)) {
        return Some(rest.trim());
    }
    let digits = line.find(|c: char| !c.is_ascii_digit())?;
    if digits == 0 {
        return None;
    }
    let rest = &line[digits..];
    rest.strip_prefix(". ")
        .or_else(|| rest.strip_prefix(") "))
        .map(str::trim)
}

/// A chapter list item's (title, file): `[Title](01-x.md)`, or a title with no file yet.
fn chapter_line(item: &str) -> (String, String) {
    if let (Some(open), Some(mid)) = (item.find('['), item.find("]("))
        && open < mid
        && let Some(end) = item[mid..].find(')').map(|i| mid + i)
    {
        let title = item[open + 1..mid].trim().to_string();
        let target = item[mid + 2..end].trim();
        let target = target
            .strip_prefix('<')
            .and_then(|t| t.strip_suffix('>'))
            .unwrap_or(target);
        let file = target
            .split(['#', '?'])
            .next()
            .unwrap_or("")
            .replace("%20", " ")
            .replace('\\', "/");
        let file = file.trim_start_matches("./").to_string();
        return (title, file);
    }
    (
        item.trim_matches(['*', '_']).trim().to_string(),
        String::new(),
    )
}

/// `file` under `book_dir`, when it names a file there (no `..`, not absolute).
fn inside(book_dir: &Path, file: &str) -> Option<PathBuf> {
    if file.contains("://") {
        return None;
    }
    let mut path = book_dir.to_path_buf();
    for part in file.split('/') {
        let rel = Path::new(part);
        let mut parts = rel.components();
        match (parts.next(), parts.next()) {
            (Some(Component::Normal(p)), None) => path.push(p),
            (Some(Component::CurDir), None) | (None, _) => {}
            _ => return None,
        }
    }
    (path != book_dir).then_some(path)
}

/// `02-self-attention.md` → `self attention`.
fn words_of_file(file: &str) -> String {
    let name = file.rsplit('/').next().unwrap_or(file);
    let stem = name.strip_suffix(".md").unwrap_or(name);
    let stem = stem.trim_start_matches(|c: char| c.is_ascii_digit());
    let stem = stem.trim_start_matches(['-', '_', ' ']);
    let words = stem.replace(['-', '_'], " ");
    if words.trim().is_empty() {
        name.to_string()
    } else {
        words.trim().to_string()
    }
}

/// The learner's place in a book.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Progress {
    #[serde(default)]
    read: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    last: Option<String>,
}

fn progress_file(book_dir: &Path) -> PathBuf {
    book_dir.join("progress.json")
}

fn load(book_dir: &Path) -> Progress {
    std::fs::read(progress_file(book_dir))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

fn store(book_dir: &Path, progress: &Progress) -> std::io::Result<()> {
    let json = serde_json::to_vec_pretty(progress).map_err(std::io::Error::other)?;
    super::notebook::write_atomic(&progress_file(book_dir), &json)
}

/// Mark the chapter `file` read, or not.
pub fn mark_read(book_dir: &Path, file: &str, read: bool) -> std::io::Result<()> {
    let mut progress = load(book_dir);
    let had = progress.read.iter().any(|r| r == file);
    if had == read {
        return Ok(());
    }
    if read {
        progress.read.push(file.to_string());
    } else {
        progress.read.retain(|r| r != file);
    }
    store(book_dir, &progress)
}

/// Remember `file` as the chapter the learner is on.
pub fn set_last(book_dir: &Path, file: &str) -> std::io::Result<()> {
    let mut progress = load(book_dir);
    if progress.last.as_deref() == Some(file) {
        return Ok(());
    }
    progress.last = Some(file.to_string());
    store(book_dir, &progress)
}

/// The chapter the learner was last on.
pub fn last(book_dir: &Path) -> Option<String> {
    load(book_dir).last.filter(|l| !l.is_empty())
}

/// The cue cards in a `trek-cards` block, as (question, answer): a JSON list of objects with
/// `q`/`a` (or `question`/`answer`, `front`/`back`), or of `[question, answer]` pairs. Forgiving
/// of a trailing comma and of curly quotes. A card with no question is left out.
pub fn cards_block(json: &str) -> Vec<(String, String)> {
    let json = json.trim();
    let value = serde_json::from_str::<serde_json::Value>(json)
        .or_else(|_| serde_json::from_str(&without_trailing_commas(json)))
        .or_else(|_| {
            let straight = json.replace(['\u{201c}', '\u{201d}'], "\"");
            serde_json::from_str(&without_trailing_commas(&straight))
        });
    let Ok(value) = value else {
        return vec![];
    };
    let list = match value {
        serde_json::Value::Array(list) => list,
        serde_json::Value::Object(mut o) => match o.remove("cards") {
            Some(serde_json::Value::Array(list)) => list,
            _ => vec![serde_json::Value::Object(o)],
        },
        _ => return vec![],
    };
    let text = |v: Option<&serde_json::Value>| match v {
        Some(serde_json::Value::String(s)) => s.trim().to_string(),
        Some(serde_json::Value::Null) | None => String::new(),
        Some(other) => other.to_string(),
    };
    list.iter()
        .filter_map(|card| {
            let (q, a) = match card {
                serde_json::Value::Object(o) => {
                    let pick = |keys: &[&str]| {
                        keys.iter()
                            .find_map(|k| o.iter().find(|(key, _)| key.eq_ignore_ascii_case(k)))
                            .map(|(_, v)| v)
                    };
                    (
                        text(pick(&["q", "question", "front", "prompt"])),
                        text(pick(&["a", "answer", "back"])),
                    )
                }
                serde_json::Value::Array(pair) => (text(pair.first()), text(pair.get(1))),
                _ => return None,
            };
            (!q.is_empty()).then_some((q, a))
        })
        .collect()
}

/// `json` with any comma that comes right before a `]` or `}` taken out (outside strings).
fn without_trailing_commas(json: &str) -> String {
    let chars: Vec<char> = json.chars().collect();
    let mut out = String::with_capacity(json.len());
    let mut in_string = false;
    let mut escaped = false;
    for (i, &c) in chars.iter().enumerate() {
        if in_string {
            out.push(c);
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                in_string = false;
            }
            continue;
        }
        if c == '"' {
            in_string = true;
        } else if c == ',' {
            let next = chars[i + 1..].iter().find(|c| !c.is_whitespace());
            if matches!(next, Some(']' | '}')) {
                continue;
            }
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp() -> PathBuf {
        std::env::temp_dir().join(format!("trek-study-{}", uuid::Uuid::new_v4()))
    }

    const BOOK: &str = "# Attention, from scratch\n\nA short course on how a transformer\nmixes tokens.\n\n\
Second paragraph, not the description.\n\n## Chapters\n\n\
1. [Vectors for tokens](01-vectors.md)\n\
2. [Self-attention](<02 self attention.md>)\n\
3. [Scaling](./03-scaling.md#top)\n\
4. Multi-head attention\n\
5. [Escape](../../secret.md)\n\
6. [Windows](chapters\\06-windows.md)\n\
7. [](07-no-title.md)\n\n\
## Notes\n\n- not a chapter\n";

    fn write_book(root: &Path) -> PathBuf {
        let book = books_dir(root).join("attention");
        std::fs::create_dir_all(book.join("chapters")).unwrap();
        std::fs::write(book.join("book.md"), BOOK.replace('\n', "\r\n")).unwrap();
        std::fs::write(book.join("01-vectors.md"), "# Vectors\n").unwrap();
        std::fs::write(book.join("02 self attention.md"), "x").unwrap();
        std::fs::write(book.join("chapters").join("06-windows.md"), "x").unwrap();
        book
    }

    #[test]
    fn a_book_lists_its_chapters() {
        let root = temp();
        let dir = write_book(&root);
        let book = read(&dir).unwrap();
        assert_eq!(book.slug, "attention");
        assert_eq!(book.title, "Attention, from scratch");
        assert_eq!(
            book.description,
            "A short course on how a transformer mixes tokens."
        );
        let rows: Vec<_> = book
            .chapters
            .iter()
            .map(|c| (c.title.as_str(), c.file.as_str(), c.exists))
            .collect();
        assert_eq!(
            rows,
            [
                ("Vectors for tokens", "01-vectors.md", true),
                ("Self-attention", "02 self attention.md", true),
                ("Scaling", "03-scaling.md", false),
                ("Multi-head attention", "", false),
                ("Windows", "chapters/06-windows.md", true),
                ("no title", "07-no-title.md", false),
            ]
        );
        assert_eq!(
            book.chapters[4].path,
            dir.join("chapters").join("06-windows.md")
        );
        assert!(read(&root).is_none());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_book_without_a_list_reads_its_files() {
        let root = temp();
        let dir = books_dir(&root).join("rust_basics");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("book.md"), "Just some words.\n").unwrap();
        std::fs::write(dir.join("02-borrowing.md"), "no heading").unwrap();
        std::fs::write(dir.join("01-ownership.md"), "# Ownership, über alles\n").unwrap();
        std::fs::write(dir.join("progress.json"), "{}").unwrap();
        let book = read(&dir).unwrap();
        assert_eq!(book.title, "rust basics");
        assert_eq!(book.description, "");
        let titles: Vec<_> = book.chapters.iter().map(|c| c.title.as_str()).collect();
        assert_eq!(titles, ["Ownership, über alles", "borrowing"]);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn progress_is_kept_per_book() {
        let root = temp();
        let dir = write_book(&root);
        assert_eq!(last(&dir), None);
        mark_read(&dir, "01-vectors.md", true).unwrap();
        mark_read(&dir, "01-vectors.md", true).unwrap();
        mark_read(&dir, "chapters/06-windows.md", true).unwrap();
        set_last(&dir, "02 self attention.md").unwrap();
        let book = read(&dir).unwrap();
        let read_ones: Vec<_> = book
            .chapters
            .iter()
            .filter(|c| c.read)
            .map(|c| c.file.as_str())
            .collect();
        assert_eq!(read_ones, ["01-vectors.md", "chapters/06-windows.md"]);
        assert_eq!(last(&dir).as_deref(), Some("02 self attention.md"));
        mark_read(&dir, "01-vectors.md", false).unwrap();
        let json: serde_json::Value =
            serde_json::from_slice(&std::fs::read(dir.join("progress.json")).unwrap()).unwrap();
        assert_eq!(
            json,
            serde_json::json!({"read": ["chapters/06-windows.md"], "last": "02 self attention.md"})
        );
        // A broken progress file reads as none, and is replaced on the next change.
        std::fs::write(dir.join("progress.json"), "{oops").unwrap();
        assert_eq!(last(&dir), None);
        set_last(&dir, "01-vectors.md").unwrap();
        assert_eq!(last(&dir).as_deref(), Some("01-vectors.md"));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn books_are_listed_newest_first() {
        let root = temp();
        assert!(books(&root).is_empty());
        write_book(&root);
        let old = books_dir(&root).join("old");
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(old.join("book.md"), "# Old\n").unwrap();
        std::fs::File::options()
            .write(true)
            .open(old.join("book.md"))
            .unwrap()
            .set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000))
            .unwrap();
        std::fs::create_dir_all(books_dir(&root).join("no-book-md")).unwrap();
        let slugs: Vec<_> = books(&root).into_iter().map(|b| b.slug).collect();
        assert_eq!(slugs, ["attention", "old"]);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn cue_cards_are_read_loosely() {
        let pairs = |v: &[(&str, &str)]| {
            v.iter()
                .map(|(q, a)| (q.to_string(), a.to_string()))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            cards_block(
                r#"[{"q": "What is 2+2?", "a": "4"}, {"question": "Softmax sums to?", "answer": 1}]"#
            ),
            pairs(&[("What is 2+2?", "4"), ("Softmax sums to?", "1")])
        );
        assert_eq!(
            cards_block("[\n  {\"Q\": \"a, b\", \"A\": \"c]\"},\n  [\"pair\", \"answer\"],\n]"),
            pairs(&[("a, b", "c]"), ("pair", "answer")])
        );
        assert_eq!(
            cards_block(
                "[{\u{201c}q\u{201d}: \u{201c}Curly?\u{201d}, \u{201c}a\u{201d}: \u{201c}Yes\u{201d},},]"
            ),
            pairs(&[("Curly?", "Yes")])
        );
        assert_eq!(
            cards_block(r#"{"cards": [{"front": "F", "back": "B"}, {"a": "no question"}]}"#),
            pairs(&[("F", "B")])
        );
        assert!(cards_block("not json").is_empty());
        assert!(cards_block("42").is_empty());
    }
}
