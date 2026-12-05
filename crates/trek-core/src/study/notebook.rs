//! The learner's notebook: what they keep from sessions (a summary, a worked solution, a quiz,
//! research notes, a saved answer) as Markdown files in `notebook/`, one per entry, named
//! `<yyyy-mm-dd>-<slug>.md` and opening with a little front matter:
//!
//! ```text
//! ---
//! kind: summary
//! title: Self-attention, in one page
//! thread: <thread id>
//! topic: Transformers
//! ---
//! ```
//!
//! The tutor writes entries too, so the reader takes a file with no front matter.

use std::path::{Path, PathBuf};

/// What an entry is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EntryKind {
    Summary,
    Research,
    Ideas,
    Solve,
    Saved,
    Quiz,
    Podcast,
    Video,
    Book,
}

impl EntryKind {
    pub const ALL: [EntryKind; 9] = [
        EntryKind::Summary,
        EntryKind::Research,
        EntryKind::Ideas,
        EntryKind::Solve,
        EntryKind::Saved,
        EntryKind::Quiz,
        EntryKind::Podcast,
        EntryKind::Video,
        EntryKind::Book,
    ];

    pub fn label(self) -> &'static str {
        match self {
            EntryKind::Summary => "Summary",
            EntryKind::Research => "Research",
            EntryKind::Ideas => "Ideas",
            EntryKind::Solve => "Worked solution",
            EntryKind::Saved => "Saved",
            EntryKind::Quiz => "Quiz",
            EntryKind::Podcast => "Podcast",
            EntryKind::Video => "Video lesson",
            EntryKind::Book => "Book",
        }
    }

    /// As the front matter writes it: `summary`.
    pub fn as_str(self) -> &'static str {
        match self {
            EntryKind::Summary => "summary",
            EntryKind::Research => "research",
            EntryKind::Ideas => "ideas",
            EntryKind::Solve => "solve",
            EntryKind::Saved => "saved",
            EntryKind::Quiz => "quiz",
            EntryKind::Podcast => "podcast",
            EntryKind::Video => "video",
            EntryKind::Book => "book",
        }
    }
}

impl std::str::FromStr for EntryKind {
    type Err = ();

    /// The front matter's word or the label, any case: `solve`, `Worked solution`.
    fn from_str(s: &str) -> Result<Self, ()> {
        let s = s.trim();
        EntryKind::ALL
            .into_iter()
            .find(|k| s.eq_ignore_ascii_case(k.as_str()) || s.eq_ignore_ascii_case(k.label()))
            .or(match s.to_ascii_lowercase().as_str() {
                "solution" | "worked" => Some(EntryKind::Solve),
                "note" | "notes" | "favourite" | "favorite" => Some(EntryKind::Saved),
                "idea" => Some(EntryKind::Ideas),
                "lesson" | "video lesson" => Some(EntryKind::Video),
                _ => None,
            })
            .ok_or(())
    }
}

/// One entry, as the notebook lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub path: PathBuf,
    pub kind: EntryKind,
    pub title: String,
    /// The thread it came from.
    pub thread: Option<String>,
    pub topic: Option<String>,
    /// When it was made (ms since the epoch): the day in its name, else when the file changed.
    pub created_ms: i64,
    pub words: usize,
    /// The start of its text, without Markdown: a line or two for the list.
    pub excerpt: String,
}

/// The notebook's folder in the study folder `dir`.
pub fn notebook_dir(dir: &Path) -> PathBuf {
    dir.join("notebook")
}

/// About how long an excerpt runs, in characters.
const EXCERPT: usize = 160;

/// Every entry in the study folder `dir`'s notebook, the newest first.
pub fn entries(dir: &Path) -> Vec<Entry> {
    let Ok(files) = std::fs::read_dir(notebook_dir(dir)) else {
        return vec![];
    };
    let mut out: Vec<Entry> = files
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("md")))
        .filter(|p| {
            !p.file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with('.'))
        })
        .filter_map(|path| entry(&path))
        .collect();
    out.sort_by(|a, b| {
        b.created_ms
            .cmp(&a.created_ms)
            .then_with(|| b.path.cmp(&a.path))
    });
    out
}

fn entry(path: &Path) -> Option<Entry> {
    let text = std::fs::read_to_string(path).ok()?;
    let (front, body) = split_front(&text);
    let field = |key: &str| {
        front
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
            .map(|(_, v)| v.clone())
            .filter(|v| !v.is_empty())
    };
    let stem = path.file_stem()?.to_string_lossy().into_owned();
    let day = day_of(&stem);
    let title = field("title")
        .or_else(|| {
            body.lines()
                .find_map(|l| l.trim().strip_prefix("# "))
                .map(|h| h.trim().to_string())
                .filter(|h| !h.is_empty())
        })
        .unwrap_or_else(|| {
            let name = match day {
                Some(_) => stem.get(11..).filter(|n| !n.is_empty()).unwrap_or(&stem),
                None => &stem,
            };
            name.replace(['-', '_'], " ")
        });
    let kind = field("kind")
        .and_then(|k| k.parse().ok())
        .unwrap_or(EntryKind::Saved);
    let modified = super::graph::modified_ms(path);
    let created_ms = match day {
        // The day in the name, at the time the file changed if that was the same day.
        Some(day) => {
            let start = local_midnight_ms(day);
            if (start..start + 86_400_000).contains(&modified) {
                modified
            } else {
                start
            }
        }
        None => modified,
    };
    Some(Entry {
        path: path.to_path_buf(),
        kind,
        excerpt: excerpt(body, &title),
        title,
        thread: field("thread"),
        topic: field("topic"),
        created_ms,
        words: body.split_whitespace().count(),
    })
}

/// The day a file name starts with: `2026-12-04-…`.
fn day_of(stem: &str) -> Option<chrono::NaiveDate> {
    let head = stem.get(..10)?;
    chrono::NaiveDate::parse_from_str(head, "%Y-%m-%d").ok()
}

fn local_midnight_ms(day: chrono::NaiveDate) -> i64 {
    use chrono::TimeZone as _;
    let midnight = day.and_hms_opt(0, 0, 0).unwrap_or_default();
    chrono::Local
        .from_local_datetime(&midnight)
        .earliest()
        .map_or_else(
            || midnight.and_utc().timestamp_millis(),
            |t| t.timestamp_millis(),
        )
}

/// The front matter's `key: value` pairs and the text after it. No front matter: none, and all
/// of the text.
fn split_front(text: &str) -> (Vec<(String, String)>, &str) {
    let text = text.trim_start_matches('\u{feff}');
    let mut lines = text.split_inclusive('\n');
    let Some(first) = lines.next() else {
        return (vec![], text);
    };
    if first.trim() != "---" {
        return (vec![], text);
    }
    let mut at = first.len();
    let mut pairs = vec![];
    for line in lines {
        at += line.len();
        let line = line.trim();
        if line == "---" || line == "..." {
            let body = text[at..].trim_start_matches(['\r', '\n']);
            return (pairs, body);
        }
        if let Some((k, v)) = line.split_once(':') {
            pairs.push((k.trim().to_string(), unquote(v.trim())));
        }
    }
    // Never closed: not front matter after all.
    (vec![], text)
}

/// A YAML scalar's value: `"a \"b\""`, `'it''s'`, or plain (a ` #` comment dropped).
fn unquote(v: &str) -> String {
    if v.len() >= 2 && v.starts_with('"') && v.ends_with('"') {
        let mut out = String::new();
        let mut chars = v[1..v.len() - 1].chars();
        while let Some(c) = chars.next() {
            if c == '\\' {
                match chars.next() {
                    Some('n') => out.push('\n'),
                    Some('t') => out.push('\t'),
                    Some(other) => out.push(other),
                    None => out.push('\\'),
                }
            } else {
                out.push(c);
            }
        }
        return out;
    }
    if v.len() >= 2 && v.starts_with('\'') && v.ends_with('\'') {
        return v[1..v.len() - 1].replace("''", "'");
    }
    v.split_once(" #")
        .map_or(v, |(head, _)| head)
        .trim()
        .to_string()
}

/// `value` as a YAML scalar on one line: plain when it can be, else double-quoted.
fn yaml(value: &str) -> String {
    let one_line = value.split_whitespace().collect::<Vec<_>>().join(" ");
    let risky = one_line.is_empty()
        || one_line.contains(':')
        || one_line.contains('#')
        || one_line.starts_with(|c: char| "\"'[]{}&*!|>%@`,?-".contains(c))
        || matches!(
            one_line.to_ascii_lowercase().as_str(),
            "true" | "false" | "yes" | "no" | "null" | "~" | "on" | "off"
        );
    if !risky {
        return one_line;
    }
    format!(
        "\"{}\"",
        one_line.replace('\\', "\\\\").replace('"', "\\\"")
    )
}

/// The start of `body` as plain text, without the heading that repeats `title`.
fn excerpt(body: &str, title: &str) -> String {
    let mut words = String::new();
    let mut fenced = false;
    for line in body.lines() {
        let line = line.trim();
        if line.starts_with("```") || line.starts_with("~~~") {
            fenced = !fenced;
            continue;
        }
        if fenced || line.is_empty() || line.starts_with("<!--") || line == "---" {
            continue;
        }
        let line = line.trim_start_matches('#').trim_start();
        if line == title {
            continue;
        }
        let line = line.trim_start_matches(['>', ' ']);
        let line = ["- ", "* ", "+ "]
            .iter()
            .find_map(|b| line.strip_prefix(b))
            .unwrap_or(line);
        let line = match line.split_once(". ") {
            Some((n, rest)) if !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()) => rest,
            _ => line,
        };
        if !words.is_empty() {
            words.push(' ');
        }
        words.push_str(&inline_plain(line));
        if words.chars().count() > EXCERPT {
            break;
        }
    }
    let words = words.split_whitespace().collect::<Vec<_>>().join(" ");
    if words.chars().count() <= EXCERPT {
        return words;
    }
    let cut: String = words.chars().take(EXCERPT).collect();
    let cut = cut.rsplit_once(' ').map_or(cut.as_str(), |(head, _)| head);
    format!("{}…", cut.trim_end_matches([',', ';', ':', '.']))
}

/// A line's text without inline Markdown: emphasis, code marks, links and images as their text.
fn inline_plain(line: &str) -> String {
    let mut out = String::new();
    let mut rest = line;
    while let Some(open) = rest.find('[') {
        let close = rest[open..].find("](").map(|i| open + i);
        let end = close.and_then(|c| rest[c..].find(')').map(|i| c + i));
        match (close, end) {
            (Some(close), Some(end)) => {
                let head = &rest[..open];
                out.push_str(head.strip_suffix('!').unwrap_or(head));
                out.push_str(&rest[open + 1..close]);
                rest = &rest[end + 1..];
            }
            _ => {
                out.push_str(&rest[..=open]);
                rest = &rest[open + 1..];
            }
        }
    }
    out.push_str(rest);
    out.replace("**", "")
        .replace("__", "")
        .replace('`', "")
        .replace(" *", " ")
        .replace("* ", " ")
        .trim_matches('*')
        .to_string()
}

/// Keep a new entry in the study folder `dir`'s notebook: `notebook/<day>-<slug>.md`, with a
/// number added when that name is taken, and commit it when the folder is a git repository.
/// Returns where it went.
pub fn save(
    dir: &Path,
    kind: EntryKind,
    title: &str,
    thread: Option<&str>,
    topic: Option<&str>,
    body: &str,
    now_ms: i64,
) -> std::io::Result<PathBuf> {
    use std::io::Write as _;
    let folder = notebook_dir(dir);
    std::fs::create_dir_all(&folder)?;
    let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
    let title = if title.is_empty() {
        kind.label().to_string()
    } else {
        title
    };
    let day = chrono::DateTime::from_timestamp_millis(now_ms)
        .unwrap_or_default()
        .with_timezone(&chrono::Local)
        .format("%Y-%m-%d")
        .to_string();
    let slug = if crate::skills::slug(&title).is_empty() {
        "note".to_string()
    } else {
        super::topic_slug(&title)
    };

    let mut text = format!("---\nkind: {}\ntitle: {}\n", kind.as_str(), yaml(&title));
    for (key, value) in [("thread", thread), ("topic", topic)] {
        if let Some(v) = value.map(str::trim).filter(|v| !v.is_empty()) {
            text.push_str(&format!("{key}: {}\n", yaml(v)));
        }
    }
    text.push_str("---\n\n");
    text.push_str(body.trim_end());
    text.push('\n');

    let mut n = 1;
    let path = loop {
        let name = if n == 1 {
            format!("{day}-{slug}.md")
        } else {
            format!("{day}-{slug}-{n}.md")
        };
        let path = folder.join(name);
        match std::fs::File::options()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(mut file) => {
                file.write_all(text.as_bytes())?;
                break path;
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && n < 10_000 => n += 1,
            Err(e) => return Err(e),
        }
    };
    if dir.join(".git").exists()
        && let Some(name) = path.file_name()
    {
        let rel = format!("notebook/{}", name.to_string_lossy());
        commit(dir, &[&rel], &format!("Notebook: {title}"));
    }
    Ok(path)
}

/// An entry's text without its front matter.
pub fn read_body(path: &Path) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    Some(split_front(&text).1.to_string())
}

/// Write `bytes` to `path` whole or not at all: a file beside it, then a rename.
pub(super) fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(format!(".{}.tmp", uuid::Uuid::new_v4().simple()));
    let tmp = PathBuf::from(tmp);
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

/// Run git in `dir`, quietly; whether it succeeded.
fn git(dir: &Path, args: &[&str]) -> bool {
    crate::procs::command(crate::git::git_program())
        .args(args)
        .current_dir(dir)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

/// Commit just `paths` (relative to `dir`) as `message`, with a name of Trek's own when git has
/// none set up. Best effort: the folder works the same uncommitted.
pub(super) fn commit(dir: &Path, paths: &[&str], message: &str) {
    let mut add = vec!["add", "--"];
    add.extend_from_slice(paths);
    if !git(dir, &add) {
        return;
    }
    let mut args = vec!["commit", "-q", "-m", message, "--"];
    args.extend_from_slice(paths);
    let mut named = vec!["-c", "user.name=Trek", "-c", "user.email=trek@localhost"];
    named.extend_from_slice(&args);
    let _ = git(dir, &args) || git(dir, &named);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp() -> PathBuf {
        std::env::temp_dir().join(format!("trek-study-{}", uuid::Uuid::new_v4()))
    }

    /// Noon on 4 December 2026, UTC.
    const NOW: i64 = 1_796_385_600_000;

    fn day(ms: i64) -> String {
        chrono::DateTime::from_timestamp_millis(ms)
            .unwrap()
            .with_timezone(&chrono::Local)
            .format("%Y-%m-%d")
            .to_string()
    }

    #[test]
    fn kinds_read_back_from_their_word_or_label() {
        for kind in EntryKind::ALL {
            assert_eq!(kind.as_str().parse(), Ok(kind));
            assert_eq!(kind.label().to_uppercase().parse(), Ok(kind));
        }
        assert_eq!("Worked solution".parse(), Ok(EntryKind::Solve));
        assert_eq!("favourite".parse(), Ok(EntryKind::Saved));
        assert_eq!("nonsense".parse::<EntryKind>(), Err(()));
    }

    #[test]
    fn an_entry_round_trips_its_front_matter() {
        let dir = temp();
        let path = save(
            &dir,
            EntryKind::Solve,
            "Why: softmax #1 \"rows\"",
            Some("thread-1"),
            Some("Transformers"),
            "# Why: softmax #1 \"rows\"\n\nEach **row** of `weights` sums to [one](https://x.y).\n",
            NOW,
        )
        .unwrap();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        assert_eq!(name, format!("{}-why-softmax-1-rows.md", day(NOW)));
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.starts_with("---\nkind: solve\ntitle: \"Why: softmax #1 \\\"rows\\\"\"\nthread: thread-1\ntopic: Transformers\n---\n\n"), "{text}");

        let all = entries(&dir);
        assert_eq!(all.len(), 1);
        let e = &all[0];
        assert_eq!(e.kind, EntryKind::Solve);
        assert_eq!(e.title, "Why: softmax #1 \"rows\"");
        assert_eq!(e.thread.as_deref(), Some("thread-1"));
        assert_eq!(e.topic.as_deref(), Some("Transformers"));
        assert_eq!(e.excerpt, "Each row of weights sums to one.");
        assert_eq!(e.words, 12);
        assert_eq!(day(e.created_ms), day(NOW));
        assert_eq!(
            read_body(&path).unwrap(),
            "# Why: softmax #1 \"rows\"\n\nEach **row** of `weights` sums to [one](https://x.y).\n"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn names_are_made_unique() {
        let dir = temp();
        let mut names = vec![];
        for _ in 0..3 {
            let p = save(&dir, EntryKind::Summary, "Attention", None, None, "x", NOW).unwrap();
            names.push(p.file_name().unwrap().to_string_lossy().into_owned());
        }
        let d = day(NOW);
        assert_eq!(
            names,
            [
                format!("{d}-attention.md"),
                format!("{d}-attention-2.md"),
                format!("{d}-attention-3.md")
            ]
        );
        // A title with no letters Trek can put in a file name, and none at all.
        let p = save(&dir, EntryKind::Quiz, "量子 ✓", None, None, "", NOW).unwrap();
        assert!(p.ends_with(format!("{d}-note.md")));
        let p = save(&dir, EntryKind::Quiz, "  ", None, Some(" "), "", NOW).unwrap();
        assert!(p.ends_with(format!("{d}-quiz.md")));
        let text = std::fs::read_to_string(&p).unwrap();
        assert_eq!(text, "---\nkind: quiz\ntitle: Quiz\n---\n\n\n");
        assert_eq!(entries(&dir).len(), 5);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn entries_without_front_matter_are_read() {
        let dir = temp();
        let folder = notebook_dir(&dir);
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(
            folder.join("2026-11-02-gradient-steps.md"),
            "\u{feff}# Größe der Schritte\r\n\r\n> A quote.\r\n\r\n```py\r\ncode()\r\n```\r\n1. First [link](a.md) ![fig](b.png)\r\n",
        )
        .unwrap();
        std::fs::write(
            folder.join("2026-11-01-plain-notes.md"),
            "Just *some* text.",
        )
        .unwrap();
        std::fs::write(
            folder.join("loose.md"),
            "---\nkind: podcast\ntitle: 'It''s loud'\n---\nbody",
        )
        .unwrap();
        std::fs::write(folder.join("unclosed.md"), "---\ntitle: x\nno end").unwrap();
        std::fs::write(folder.join("not-markdown.txt"), "x").unwrap();
        let all = entries(&dir);
        let titles: Vec<_> = all.iter().map(|e| e.title.as_str()).collect();
        // Undated ones date from the file (now), so they come first.
        assert_eq!(titles.len(), 4);
        assert_eq!(&titles[2..], ["Größe der Schritte", "plain notes"]);
        let loose = all.iter().find(|e| e.title == "It's loud").unwrap();
        assert_eq!(loose.kind, EntryKind::Podcast);
        let unclosed = all.iter().find(|e| e.title == "unclosed").unwrap();
        assert_eq!(unclosed.kind, EntryKind::Saved);
        assert_eq!(all[2].excerpt, "A quote. First link fig");
        assert_eq!(all[3].excerpt, "Just some text.");
        assert_eq!(
            all[3].created_ms,
            local_midnight_ms(day_of("2026-11-01").unwrap())
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn long_excerpts_end_at_a_word() {
        let body = "word ".repeat(100);
        let e = excerpt(&body, "t");
        assert!(e.ends_with("word…"));
        assert!(e.chars().count() <= EXCERPT + 1);
    }

    #[test]
    fn a_saved_entry_is_committed() {
        let dir = temp();
        std::fs::create_dir_all(&dir).unwrap();
        if !git(&dir, &["init", "-q"]) {
            return; // no git here
        }
        save(&dir, EntryKind::Ideas, "Next steps", None, None, "x", NOW).unwrap();
        let out = crate::procs::command(crate::git::git_program())
            .args(["log", "--format=%s"])
            .current_dir(&dir)
            .output()
            .unwrap();
        assert_eq!(
            String::from_utf8_lossy(&out.stdout).trim(),
            "Notebook: Next steps"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn atomic_writes_replace_the_file() {
        let dir = temp();
        let file = dir.join("a").join("b.json");
        write_atomic(&file, b"1").unwrap();
        write_atomic(&file, b"2").unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), b"2");
        assert_eq!(
            std::fs::read_dir(file.parent().unwrap()).unwrap().count(),
            1
        );
        let _ = std::fs::remove_dir_all(dir);
    }
}
