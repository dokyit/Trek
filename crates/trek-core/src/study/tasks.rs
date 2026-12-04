//! The study plan: a board of tasks in `tasks.md` (To do, Doing, Done) that the learner and the
//! tutor both edit, a calendar of it with the reviews due each day, and the same as an `.ics`
//! file a calendar app can subscribe to.
//!
//! ```markdown
//! # Study plan
//!
//! ## To do
//!
//! - [ ] Past paper 2024 · due 2026-12-06 · map: transformers
//!
//! ## Doing
//!
//! ## Done
//!
//! - [x] Read chapter 3
//! ```

use super::review::{self, Phase};
use chrono::{Duration, NaiveDate};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

/// A column of the board.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Column {
    #[default]
    Todo,
    Doing,
    Done,
}

impl Column {
    pub const ALL: [Column; 3] = [Column::Todo, Column::Doing, Column::Done];

    /// Its heading in `tasks.md`.
    pub fn label(self) -> &'static str {
        match self {
            Column::Todo => "To do",
            Column::Doing => "Doing",
            Column::Done => "Done",
        }
    }

    fn from_heading(heading: &str) -> Option<Column> {
        let h: String = heading
            .chars()
            .filter(|c| c.is_alphanumeric())
            .collect::<String>()
            .to_lowercase();
        match h.as_str() {
            "todo" => Some(Column::Todo),
            "doing" | "inprogress" => Some(Column::Doing),
            "done" => Some(Column::Done),
            _ => None,
        }
    }
}

/// A task on the board.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Task {
    pub text: String,
    /// `yyyy-mm-dd`.
    pub due: Option<String>,
    /// The slug of the map it's about.
    pub map: Option<String>,
    pub column: Column,
}

fn tasks_file(dir: &Path) -> PathBuf {
    dir.join("tasks.md")
}

const MIDDLE_DOT: &str = " · ";

/// A task line (`- [ ] …`, `- [x] …`), if `line` is one; its column is `section`'s unless ticked.
fn task_line(line: &str, section: Option<Column>) -> Option<Task> {
    let t = line.trim_start();
    let rest = t.strip_prefix("- ").or_else(|| t.strip_prefix("* "))?;
    let (ticked, rest) = match rest.strip_prefix("[ ]") {
        Some(r) => (false, r),
        None => (
            true,
            rest.strip_prefix("[x]")
                .or_else(|| rest.strip_prefix("[X]"))?,
        ),
    };
    let mut task = Task {
        column: if ticked {
            Column::Done
        } else {
            match section {
                Some(Column::Done) | None => Column::Todo,
                Some(c) => c,
            }
        },
        ..Task::default()
    };
    let mut text: Vec<&str> = vec![];
    for (i, field) in rest.trim().split(MIDDLE_DOT).map(str::trim).enumerate() {
        let lower = field.to_ascii_lowercase();
        if i > 0
            && (lower.starts_with("due ") || lower.starts_with("due:"))
            && parse_date(&field[4..]).is_some()
        {
            task.due = Some(field[4..].trim().to_string());
        } else if i > 0 && lower.starts_with("map:") {
            task.map = Some(field[4..].trim().to_string());
        } else {
            text.push(field);
        }
    }
    task.text = text.join(MIDDLE_DOT);
    Some(task)
}

/// `tasks.md` as read: its tasks and whatever else it says, so writing it back keeps that.
#[derive(Debug, Default)]
struct Doc {
    title: Option<String>,
    /// Lines before the first column.
    head: Vec<String>,
    /// Lines in each column that aren't tasks (by `Column::ALL` index).
    notes: [Vec<String>; 3],
    /// Sections that aren't columns, kept as they are.
    extra: Vec<String>,
    tasks: Vec<Task>,
}

fn column_index(c: Column) -> usize {
    match c {
        Column::Todo => 0,
        Column::Doing => 1,
        Column::Done => 2,
    }
}

fn parse_doc(text: &str) -> Doc {
    enum At {
        Head,
        Col(Column),
        Other,
    }
    let mut doc = Doc::default();
    let mut at = At::Head;
    for line in text.lines() {
        if let Some(h) = line.strip_prefix("## ") {
            at = match Column::from_heading(h) {
                Some(c) => At::Col(c),
                None => {
                    doc.extra.push(line.to_string());
                    At::Other
                }
            };
            continue;
        }
        if doc.title.is_none()
            && matches!(at, At::Head)
            && let Some(t) = line.strip_prefix("# ")
        {
            doc.title = Some(t.trim().to_string());
            continue;
        }
        let section = match at {
            At::Col(c) => Some(c),
            _ => None,
        };
        if let Some(task) = task_line(line, section) {
            doc.tasks.push(task);
            continue;
        }
        let keep = match at {
            At::Head => &mut doc.head,
            At::Col(c) => &mut doc.notes[column_index(c)],
            At::Other => &mut doc.extra,
        };
        // Blank lines are spacing, which writing puts back; a section's own keep their place.
        if !line.trim().is_empty() || matches!(at, At::Other) {
            keep.push(line.to_string());
        }
    }
    while doc.extra.last().is_some_and(|l| l.trim().is_empty()) {
        doc.extra.pop();
    }
    doc
}

fn task_markdown(t: &Task) -> String {
    let mut line = format!(
        "- [{}] {}",
        if t.column == Column::Done { "x" } else { " " },
        t.text.trim()
    );
    if let Some(due) = t.due.as_deref().filter(|d| !d.trim().is_empty()) {
        let _ = write!(line, "{MIDDLE_DOT}due {}", due.trim());
    }
    if let Some(map) = t.map.as_deref().filter(|m| !m.trim().is_empty()) {
        let _ = write!(line, "{MIDDLE_DOT}map: {}", map.trim());
    }
    line
}

fn render_doc(doc: &Doc) -> String {
    let mut out = format!("# {}\n", doc.title.as_deref().unwrap_or("Study plan"));
    if !doc.head.is_empty() {
        out.push('\n');
        for l in &doc.head {
            out.push_str(l);
            out.push('\n');
        }
    }
    for c in Column::ALL {
        let _ = write!(out, "\n## {}\n", c.label());
        let notes = &doc.notes[column_index(c)];
        if !notes.is_empty() {
            out.push('\n');
            for l in notes {
                out.push_str(l);
                out.push('\n');
            }
        }
        let tasks: Vec<&Task> = doc.tasks.iter().filter(|t| t.column == c).collect();
        if !tasks.is_empty() {
            out.push('\n');
            for t in tasks {
                out.push_str(&task_markdown(t));
                out.push('\n');
            }
        }
    }
    if !doc.extra.is_empty() {
        out.push('\n');
        for l in &doc.extra {
            out.push_str(l);
            out.push('\n');
        }
    }
    out
}

/// The tasks in `tasks.md`'s text, in the order written.
pub fn parse(text: &str) -> Vec<Task> {
    parse_doc(text).tasks
}

/// `tasks` as `tasks.md`: each column under its heading, tasks in their order within it.
pub fn render(tasks: &[Task]) -> String {
    render_doc(&Doc {
        tasks: tasks.to_vec(),
        ..Doc::default()
    })
}

fn load_doc(dir: &Path) -> Doc {
    parse_doc(&std::fs::read_to_string(tasks_file(dir)).unwrap_or_default())
}

fn save_doc(dir: &Path, doc: &Doc) -> std::io::Result<()> {
    review::write_atomic(&tasks_file(dir), render_doc(doc).as_bytes())
}

/// The board: every task in `tasks.md`, in the order written. Indexes into it are what
/// [`move_to`] and [`remove`] take.
pub fn board(dir: &Path) -> Vec<Task> {
    load_doc(dir).tasks
}

/// Add `task` at the end of its column.
pub fn add(dir: &Path, task: Task) -> std::io::Result<()> {
    let mut doc = load_doc(dir);
    doc.tasks.push(task);
    save_doc(dir, &doc)
}

fn not_found(index: usize) -> std::io::Error {
    std::io::Error::new(
        std::io::ErrorKind::NotFound,
        format!("no task {index} on the board"),
    )
}

/// Move the board's task `index` to the end of `column`.
pub fn move_to(dir: &Path, index: usize, column: Column) -> std::io::Result<()> {
    let mut doc = load_doc(dir);
    if index >= doc.tasks.len() {
        return Err(not_found(index));
    }
    let mut task = doc.tasks.remove(index);
    task.column = column;
    doc.tasks.push(task);
    save_doc(dir, &doc)
}

/// Take the board's task `index` off it.
pub fn remove(dir: &Path, index: usize) -> std::io::Result<()> {
    let mut doc = load_doc(dir);
    if index >= doc.tasks.len() {
        return Err(not_found(index));
    }
    doc.tasks.remove(index);
    save_doc(dir, &doc)
}

/// One day of the plan.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DayPlan {
    /// `yyyy-mm-dd`: a study day (from 04:00).
    pub date: String,
    /// Tasks not done that are due this day (and, today, those overdue).
    pub tasks: Vec<Task>,
    /// Cards due this day (and, today, those overdue).
    pub reviews_due: u32,
}

fn parse_date(text: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(text.trim(), "%Y-%m-%d").ok()
}

/// The next `days` study days from today: what's due on each.
pub fn calendar(dir: &Path, now_ms: i64, days: usize) -> Vec<DayPlan> {
    let today = review::study_date(now_ms);
    let mut out: Vec<DayPlan> = (0..days)
        .map(|i| DayPlan {
            date: (today + Duration::days(i as i64))
                .format("%Y-%m-%d")
                .to_string(),
            ..DayPlan::default()
        })
        .collect();
    let slot = |date: NaiveDate| -> Option<usize> {
        let i = (date - today).num_days().max(0);
        (i < days as i64).then_some(i as usize)
    };
    for task in board(dir) {
        if task.column == Column::Done {
            continue;
        }
        if let Some(i) = task.due.as_deref().and_then(parse_date).and_then(slot) {
            out[i].tasks.push(task);
        }
    }
    let store = review::Store::load(dir);
    for item in review::items(dir) {
        let Some(state) = store.states.get(&item.id) else {
            continue;
        };
        if state.phase == Phase::New {
            continue;
        }
        if let Some(i) = slot(review::study_date(state.due_ms)) {
            out[i].reviews_due += 1;
        }
    }
    out
}

/// Text for an iCalendar value: backslash, semicolon, comma and line breaks escaped.
fn ics_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            ';' => out.push_str("\\;"),
            ',' => out.push_str("\\,"),
            '\n' => out.push_str("\\n"),
            '\r' => {}
            c => out.push(c),
        }
    }
    out
}

/// A content line folded to 75 octets a line (continuations start with a space), ending CRLF.
fn ics_line(out: &mut String, line: &str) {
    let mut width = 0;
    let mut limit = 75;
    for c in line.chars() {
        let n = c.len_utf8();
        if width + n > limit {
            out.push_str("\r\n ");
            width = 1;
            limit = 75;
        }
        out.push(c);
        width += n;
    }
    out.push_str("\r\n");
}

fn ics_date(date: NaiveDate) -> String {
    date.format("%Y%m%d").to_string()
}

fn short_hash(text: &str) -> String {
    use sha2::{Digest, Sha256};
    hex::encode(Sha256::digest(text.as_bytes()))[..16].to_string()
}

fn all_day(out: &mut String, uid: &str, stamp: &str, date: NaiveDate, summary: &str, about: &str) {
    ics_line(out, "BEGIN:VEVENT");
    ics_line(out, &format!("UID:{uid}"));
    ics_line(out, &format!("DTSTAMP:{stamp}"));
    ics_line(out, &format!("DTSTART;VALUE=DATE:{}", ics_date(date)));
    ics_line(
        out,
        &format!("DTEND;VALUE=DATE:{}", ics_date(date + Duration::days(1))),
    );
    ics_line(out, &format!("SUMMARY:{}", ics_text(summary)));
    if !about.is_empty() {
        ics_line(out, &format!("DESCRIPTION:{}", ics_text(about)));
    }
    ics_line(out, "TRANSP:TRANSPARENT");
    ics_line(out, "END:VEVENT");
}

/// The plan as an iCalendar file: an all-day event for each task not done that has a due date,
/// and one a day for the cards due over the next 14 days.
pub fn ics(dir: &Path, now_ms: i64) -> String {
    let stamp = chrono::DateTime::from_timestamp_millis(now_ms)
        .unwrap_or_default()
        .format("%Y%m%dT%H%M%SZ")
        .to_string();
    let mut out = String::new();
    ics_line(&mut out, "BEGIN:VCALENDAR");
    ics_line(&mut out, "VERSION:2.0");
    ics_line(&mut out, "PRODID:-//Trek//Study//EN");
    ics_line(&mut out, "CALSCALE:GREGORIAN");
    ics_line(&mut out, "X-WR-CALNAME:Study plan");
    for task in board(dir) {
        if task.column == Column::Done {
            continue;
        }
        let Some(due) = task.due.as_deref().and_then(parse_date) else {
            continue;
        };
        let uid = format!(
            "{}@study.trek",
            short_hash(&format!("{}\n{}", task.text.trim(), ics_date(due)))
        );
        let about = task
            .map
            .as_deref()
            .map(|m| format!("Map: {m}"))
            .unwrap_or_default();
        all_day(&mut out, &uid, &stamp, due, task.text.trim(), &about);
    }
    for day in calendar(dir, now_ms, 14) {
        if day.reviews_due == 0 {
            continue;
        }
        let Some(date) = parse_date(&day.date) else {
            continue;
        };
        let summary = if day.reviews_due == 1 {
            "Review 1 card".to_string()
        } else {
            format!("Review {} cards", day.reviews_due)
        };
        let uid = format!("review-{}@study.trek", ics_date(date));
        all_day(&mut out, &uid, &stamp, date, &summary, "");
    }
    ics_line(&mut out, "END:VCALENDAR");
    out
}

/// Write the plan to `study.ics` in the study folder; its path.
pub fn write_ics(dir: &Path, now_ms: i64) -> std::io::Result<PathBuf> {
    let path = dir.join("study.ics");
    review::write_atomic(&path, ics(dir, now_ms).as_bytes())?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{Local, TimeZone};

    fn temp() -> PathBuf {
        std::env::temp_dir().join(format!("trek-study-{}", uuid::Uuid::new_v4()))
    }

    fn noon(y: i32, m: u32, d: u32) -> i64 {
        Local
            .with_ymd_and_hms(y, m, d, 12, 0, 0)
            .single()
            .unwrap()
            .timestamp_millis()
    }

    fn task(text: &str, due: Option<&str>, map: Option<&str>, column: Column) -> Task {
        Task {
            text: text.into(),
            due: due.map(Into::into),
            map: map.map(Into::into),
            column,
        }
    }

    #[test]
    fn tasks_round_trip() {
        let tasks = vec![
            task(
                "Past paper 2024",
                Some("2026-12-06"),
                Some("transformers"),
                Column::Todo,
            ),
            task("Flash cards, chapter 2", None, None, Column::Todo),
            task(
                "Read · then summarise",
                None,
                Some("attention"),
                Column::Doing,
            ),
            task("Read chapter 3", Some("2026-12-01"), None, Column::Done),
        ];
        let text = render(&tasks);
        assert!(text.starts_with("# Study plan\n\n## To do\n\n- [ ] Past paper 2024 · due 2026-12-06 · map: transformers\n"));
        assert!(text.contains("## Done\n\n- [x] Read chapter 3 · due 2026-12-01\n"));
        assert_eq!(parse(&text), tasks);
        assert_eq!(render(&parse(&text)), text);
    }

    #[test]
    fn hand_edits_are_read_and_kept() {
        let text = "# My plan\n\nExams in June.\n\n## To do\n- [ ] A\n- [x] ticked in To do\n\
                    Some note\n\n## In progress\n* [ ] B · due: 2026-12-05\n\n## Ideas\n\nmaybe later\n- not a task\n";
        let tasks = parse(text);
        assert_eq!(
            tasks,
            vec![
                task("A", None, None, Column::Todo),
                task("ticked in To do", None, None, Column::Done),
                task("B", Some("2026-12-05"), None, Column::Doing),
            ]
        );
        let dir = temp();
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("tasks.md"), text).unwrap();
        add(&dir, task("C", None, None, Column::Todo)).unwrap();
        let out = std::fs::read_to_string(dir.join("tasks.md")).unwrap();
        assert!(out.starts_with("# My plan\n\nExams in June.\n"));
        assert!(out.contains("## To do\n\nSome note\n\n- [ ] A\n- [ ] C\n"));
        assert!(out.contains("## Ideas\n\nmaybe later\n- not a task\n"));
        assert!(!dir.join("tasks.md.tmp").exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn board_moves_and_removes() {
        let dir = temp();
        assert!(board(&dir).is_empty());
        add(&dir, task("one", None, None, Column::Todo)).unwrap();
        add(&dir, task("two", None, None, Column::Todo)).unwrap();
        add(&dir, task("three", None, None, Column::Todo)).unwrap();
        move_to(&dir, 0, Column::Doing).unwrap();
        let b = board(&dir);
        assert_eq!(
            b.iter()
                .map(|t| (t.text.as_str(), t.column))
                .collect::<Vec<_>>(),
            [
                ("two", Column::Todo),
                ("three", Column::Todo),
                ("one", Column::Doing)
            ]
        );
        move_to(&dir, 2, Column::Done).unwrap();
        remove(&dir, 0).unwrap();
        let b = board(&dir);
        assert_eq!(
            b.iter()
                .map(|t| (t.text.as_str(), t.column))
                .collect::<Vec<_>>(),
            [("three", Column::Todo), ("one", Column::Done)]
        );
        assert!(move_to(&dir, 9, Column::Done).is_err());
        assert!(remove(&dir, 9).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    fn with_reviews(dir: &Path, now: i64) {
        std::fs::create_dir_all(dir.join("map")).unwrap();
        std::fs::write(
            dir.join("map/t.md"),
            "# T\n\n## Cards\n- **c1** Q: q1 A: a1\n- **c2** Q: q2 A: a2\n- **c3** Q: q3 A: a3\n",
        )
        .unwrap();
        // c1 overdue (graduated weeks ago), c2 due in 8 days (Easy), c3 learning today.
        let weeks_ago = now - 30 * 86_400_000;
        review::rate(dir, "t#c1", 0, review::Rating::Easy, weeks_ago).unwrap();
        review::rate(dir, "t#c2", 0, review::Rating::Easy, now).unwrap();
        review::rate(dir, "t#c3", 0, review::Rating::Good, now).unwrap();
    }

    #[test]
    fn calendar_counts_reviews_and_tasks_per_day() {
        let dir = temp();
        let now = noon(2026, 12, 4);
        with_reviews(&dir, now);
        add(
            &dir,
            task("Overdue", Some("2026-12-01"), None, Column::Todo),
        )
        .unwrap();
        add(&dir, task("Soon", Some("2026-12-06"), None, Column::Doing)).unwrap();
        add(
            &dir,
            task("Finished", Some("2026-12-06"), None, Column::Done),
        )
        .unwrap();
        add(&dir, task("Far", Some("2027-03-01"), None, Column::Todo)).unwrap();
        let cal = calendar(&dir, now, 10);
        assert_eq!(cal.len(), 10);
        assert_eq!(cal[0].date, "2026-12-04");
        assert_eq!(cal[0].reviews_due, 2);
        assert_eq!(cal[0].tasks.len(), 1);
        assert_eq!(cal[0].tasks[0].text, "Overdue");
        assert_eq!(cal[2].tasks.len(), 1);
        assert_eq!(cal[2].tasks[0].text, "Soon");
        assert_eq!(cal[8].reviews_due, 1);
        assert_eq!(cal.iter().map(|d| d.reviews_due).sum::<u32>(), 3);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn ics_is_crlf_folded_and_escaped() {
        let dir = temp();
        let now = noon(2026, 12, 4);
        with_reviews(&dir, now);
        let long = "Work through the 2024 paper; questions 1, 2 and 3 \\ then mark it against the scheme, slowly";
        add(
            &dir,
            task(long, Some("2026-12-06"), Some("transformers"), Column::Todo),
        )
        .unwrap();
        add(
            &dir,
            task("Done already", Some("2026-12-06"), None, Column::Done),
        )
        .unwrap();
        let ics = ics(&dir, now);
        assert!(ics.starts_with("BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//Trek//Study//EN\r\n"));
        assert!(ics.ends_with("END:VCALENDAR\r\n"));
        // Every line ends CRLF and is at most 75 octets.
        assert!(!ics.replace("\r\n", "").contains('\n'));
        for line in ics.split("\r\n") {
            assert!(line.len() <= 75, "{line}");
        }
        // Unfolded, the summary is escaped.
        let unfolded = ics.replace("\r\n ", "");
        assert!(unfolded.contains(
            "SUMMARY:Work through the 2024 paper\\; questions 1\\, 2 and 3 \\\\ then mark it against the scheme\\, slowly\r\n"
        ));
        assert!(unfolded.contains("DTSTART;VALUE=DATE:20261206\r\nDTEND;VALUE=DATE:20261207\r\n"));
        assert!(unfolded.contains("DESCRIPTION:Map: transformers\r\n"));
        assert!(!unfolded.contains("Done already"));
        assert!(unfolded.contains("UID:review-20261204@study.trek\r\n"));
        assert!(unfolded.contains("SUMMARY:Review 2 cards\r\n"));
        assert!(unfolded.contains("SUMMARY:Review 1 card\r\n"));
        // UIDs are stable.
        assert_eq!(ics, super::ics(&dir, now));
        let path = write_ics(&dir, now).unwrap();
        assert_eq!(path.file_name().unwrap(), "study.ics");

        // Folding counts octets, not characters, and never splits one.
        let mut out = String::new();
        ics_line(&mut out, &format!("SUMMARY:{}", "é".repeat(60)));
        for line in out.trim_end_matches("\r\n").split("\r\n") {
            assert!(line.len() <= 75);
        }
        assert_eq!(
            out.replace("\r\n ", ""),
            format!("SUMMARY:{}\r\n", "é".repeat(60))
        );
        let _ = std::fs::remove_dir_all(dir);
    }
}
