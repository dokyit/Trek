//! Progress: what the learner has done day by day, how well each map's claims are held, and a
//! report of both that a parent or teacher can read (and print) without Trek.

use super::review::{self, Memory};
use chrono::{Datelike, Duration, NaiveDate};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use trek_i18n::t;

/// One day's study.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Day {
    /// `yyyy-mm-dd`, local.
    pub date: String,
    /// Sessions started.
    pub sessions: u32,
    /// Cards reviewed and missed questions retried.
    pub reviews: u32,
    /// Problems logged under the maps' `## Practice`.
    pub practised: u32,
}

impl Day {
    pub fn total(&self) -> u32 {
        self.sessions + self.reviews + self.practised
    }
}

/// A session as `sessions.json` keeps it, read loosely (whatever kinds it names).
struct SessionRecord {
    started_at: i64,
    kind: String,
    topic: String,
}

fn session_records(dir: &Path) -> Vec<SessionRecord> {
    let all: Vec<serde_json::Value> = std::fs::read(dir.join("sessions.json"))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    let mut out: Vec<SessionRecord> = all
        .iter()
        .filter_map(|s| {
            Some(SessionRecord {
                started_at: s.get("started_at")?.as_i64()?,
                kind: s
                    .get("kind")
                    .and_then(|k| k.as_str())
                    .unwrap_or("learn")
                    .to_string(),
                topic: s
                    .get("topic")
                    .and_then(|k| k.as_str())
                    .unwrap_or("")
                    .to_string(),
            })
        })
        .collect();
    out.sort_by_key(|s| std::cmp::Reverse(s.started_at));
    out
}

fn ymd(date: NaiveDate) -> String {
    date.format("%Y-%m-%d").to_string()
}

/// The last `days` days ending today (local), oldest first, each with what was done that day:
/// sessions started (`sessions.json`), reviews (`review.json`'s log and the bank's retries) and
/// problems practised (the maps' `## Practice` dates).
pub fn activity(dir: &Path, days: usize, now_ms: i64) -> Vec<Day> {
    if days == 0 {
        return vec![];
    }
    let today = review::local_date(now_ms);
    let first = today - Duration::days(days as i64 - 1);
    let mut out: Vec<Day> = (0..days)
        .map(|i| Day {
            date: ymd(first + Duration::days(i as i64)),
            ..Day::default()
        })
        .collect();
    let slot = |date: NaiveDate| -> Option<usize> {
        let i = (date - first).num_days();
        (0..days as i64).contains(&i).then_some(i as usize)
    };
    for s in session_records(dir) {
        if let Some(i) = slot(review::local_date(s.started_at)) {
            out[i].sessions += 1;
        }
    }
    for l in review::Store::load(dir).log {
        if let Some(i) = slot(review::local_date(l.at_ms)) {
            out[i].reviews += 1;
        }
    }
    for m in review::bank(dir) {
        for (at, _) in m.tries {
            if let Some(i) = slot(review::local_date(at)) {
                out[i].reviews += 1;
            }
        }
    }
    for map in review::maps(dir) {
        for (date, _) in map.practice {
            if let Some(i) = NaiveDate::parse_from_str(&date, "%Y-%m-%d")
                .ok()
                .and_then(slot)
            {
                out[i].practised += 1;
            }
        }
    }
    out
}

/// Days in a row with any study, ending today, or yesterday when today has none yet.
pub fn streak(activity: &[Day]) -> u32 {
    let mut days = activity.iter().rev().peekable();
    if days.peek().is_some_and(|d| d.total() == 0) {
        days.next();
    }
    days.take_while(|d| d.total() > 0).count() as u32
}

/// How well one map is held.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Strength {
    /// Claims the map lists.
    pub claims: usize,
    /// Claims with cards.
    pub with_cards: usize,
    /// Not due, and likely recalled (85% or better).
    pub solid: usize,
    pub due: usize,
    pub learning: usize,
    pub new: usize,
}

/// Each map's strength at `now_ms`, by slug.
pub fn strengths(dir: &Path, now_ms: i64) -> BTreeMap<String, Strength> {
    let mut out: BTreeMap<String, Strength> = review::maps(dir)
        .into_iter()
        .map(|m| {
            (
                m.slug,
                Strength {
                    claims: m.claims.len(),
                    ..Strength::default()
                },
            )
        })
        .collect();
    for (id, m) in review::memory(dir, now_ms) {
        let slug = id.split('#').next().unwrap_or("").to_string();
        let s = out.entry(slug).or_default();
        s.with_cards += 1;
        match m {
            Memory::New => s.new += 1,
            Memory::Learning => s.learning += 1,
            Memory::Due => s.due += 1,
            Memory::Solid(r) if r >= 0.85 => s.solid += 1,
            Memory::Solid(_) => {}
        }
    }
    out
}

/// Text made safe for HTML.
fn esc(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

/// A kind as a label: `practice` → "Practice"; one this build doesn't know, as it's written.
fn kind_label(kind: &str) -> String {
    match kind {
        "learn" => t!("study-kind-learn"),
        "practice" => t!("study-kind-practice"),
        "quiz" => t!("study-kind-quiz"),
        "solve" => t!("study-kind-solve"),
        "research" => t!("study-kind-research"),
        "read" => t!("study-kind-read"),
        "book" => t!("study-kind-book"),
        "lesson" => t!("study-kind-lesson"),
        other => {
            let mut c = other.chars();
            match c.next() {
                Some(f) => f.to_uppercase().chain(c).collect(),
                None => String::new(),
            }
        }
    }
}

const HEAT: [&str; 5] = ["#E3E8F0", "#C3D2E8", "#8FAAD3", "#557DB8", "#2B4F87"];

fn heat(total: u32) -> &'static str {
    match total {
        0 => HEAT[0],
        1..=4 => HEAT[1],
        5..=14 => HEAT[2],
        15..=39 => HEAT[3],
        _ => HEAT[4],
    }
}

/// The last 12 weeks as a grid: a column a week (Monday at the top), a square a day.
fn heatmap(days: &[Day], today: NaiveDate) -> String {
    const CELL: usize = 12;
    const GAP: usize = 3;
    let pitch = CELL + GAP;
    let width = 12 * pitch - GAP;
    let height = 7 * pitch - GAP;
    let mut svg = format!(
        "<svg class=\"heat\" viewBox=\"0 0 {width} {height}\" width=\"{width}\" height=\"{height}\" role=\"img\" aria-label=\"{}\">",
        esc(&t!("study-report-heat"))
    );
    let n = days.len();
    for (i, d) in days.iter().enumerate() {
        let date = today - Duration::days((n - 1 - i) as i64);
        let row = date.weekday().num_days_from_monday() as usize;
        // The column counts back from this week's.
        let weeks_back = (today.weekday().num_days_from_monday() as usize + (n - 1 - i)) / 7;
        if weeks_back > 11 {
            continue;
        }
        let col = 11 - weeks_back;
        let _ = write!(
            svg,
            "<rect x=\"{}\" y=\"{}\" width=\"{CELL}\" height=\"{CELL}\" rx=\"2\" fill=\"{}\"><title>{}</title></rect>",
            col * pitch,
            row * pitch,
            heat(d.total()),
            esc(&t!(
                "study-report-day",
                date = &d.date,
                sessions = d.sessions,
                reviews = d.reviews,
                practised = d.practised
            )),
        );
    }
    svg.push_str("</svg>");
    svg
}

const STYLE: &str = "
:root { --paper: #F4F6FA; --card: #FFFFFF; --ink: #1B2433; --muted: #5B6677; --line: #DDE3EC; }
* { box-sizing: border-box; }
body { margin: 0; background: var(--paper); color: var(--ink);
  font: 15px/1.5 -apple-system, BlinkMacSystemFont, \"Segoe UI\", system-ui, sans-serif; }
main { max-width: 760px; margin: 0 auto; padding: 32px 16px 48px; }
h1 { font-size: 24px; margin: 0 0 2px; font-weight: 650; }
h2 { font-size: 15px; margin: 28px 0 10px; font-weight: 650; }
.meta, .note, footer { color: var(--muted); }
.meta { margin: 0; }
.stats { display: grid; grid-template-columns: repeat(auto-fit, minmax(120px, 1fr)); gap: 10px; margin-top: 20px; }
.stat { background: var(--card); border: 1px solid var(--line); border-radius: 10px; padding: 10px 12px; }
.stat b { display: block; font-size: 22px; font-weight: 650; font-variant-numeric: tabular-nums; }
.stat span { color: var(--muted); font-size: 13px; }
.panel { background: var(--card); border: 1px solid var(--line); border-radius: 10px; padding: 14px; overflow-x: auto; }
.heat { display: block; max-width: 100%; height: auto; }
.legend { display: flex; gap: 4px; align-items: center; color: var(--muted); font-size: 12px; margin-top: 8px; }
.legend i { width: 10px; height: 10px; border-radius: 2px; display: inline-block; }
table { width: 100%; border-collapse: collapse; font-variant-numeric: tabular-nums; }
th, td { text-align: left; padding: 6px 8px; border-bottom: 1px solid var(--line); vertical-align: top; }
th { color: var(--muted); font-weight: 550; font-size: 13px; }
td.n, th.n { text-align: right; }
tr:last-child td { border-bottom: none; }
footer { margin-top: 32px; font-size: 12px; }
@media print { body { background: #fff; } .stat, .panel { break-inside: avoid; } main { padding-top: 0; } }
";

/// A progress report as one self-contained HTML page, for reading or printing away from Trek:
/// the learner, the last 12 weeks day by day, each map's claims and how well they're held,
/// recent sessions and what's due. In the language Trek is in when it's made.
pub fn report_html(dir: &Path, learner: &str, now_ms: i64) -> String {
    let today = review::local_date(now_ms);
    let span = 77 + today.weekday().num_days_from_monday() as usize + 1;
    let days = activity(dir, span, now_ms);
    let streak = streak(&days);
    let (queue, counts) = review::queue(dir, now_ms, None);
    let strengths = strengths(dir, now_ms);
    let maps = review::maps(dir);
    let sessions = session_records(dir);
    let store = review::Store::load(dir);

    // When each map was last studied: its latest practice or review.
    let mut last: BTreeMap<String, String> = BTreeMap::new();
    let mut note = |slug: &str, date: String| {
        let e = last.entry(slug.to_string()).or_default();
        if date > *e {
            *e = date;
        }
    };
    for m in &maps {
        for (date, _) in &m.practice {
            note(&m.slug, date.clone());
        }
    }
    for l in &store.log {
        let slug = l.item.split('#').next().unwrap_or("");
        note(slug, ymd(review::local_date(l.at_ms)));
    }

    let mut h = String::new();
    let title = if learner.trim().is_empty() {
        t!("study-report-title")
    } else {
        t!("study-report-title-of", learner = learner.trim())
    };
    let _ = write!(
        h,
        "<!doctype html>\n<html lang=\"{}\">\n<head>\n<meta charset=\"utf-8\">\n\
<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
<title>{}</title>\n<style>{STYLE}</style>\n</head>\n<body>\n<main>\n",
        trek_i18n::current().code,
        esc(&title)
    );
    let _ = writeln!(
        h,
        "<header><h1>{}</h1><p class=\"meta\">{} · {}</p></header>",
        esc(&title),
        esc(&t!(
            "study-report-date",
            day = today.day(),
            month = today.month(),
            year = today.year()
        )),
        esc(&if learner.trim().is_empty() {
            t!("study-folder")
        } else {
            learner.trim().to_string()
        }),
    );

    let total_sessions: u32 = days.iter().map(|d| d.sessions).sum();
    let total_reviews: u32 = days.iter().map(|d| d.reviews).sum();
    let stat = |n: String, label: String| {
        format!(
            "<div class=\"stat\"><b>{}</b><span>{}</span></div>",
            esc(&n),
            esc(&label)
        )
    };
    h.push_str("<section class=\"stats\">");
    h.push_str(&stat(
        streak.to_string(),
        t!("study-report-streak", count = streak),
    ));
    h.push_str(&stat(
        total_sessions.to_string(),
        t!("study-report-sessions"),
    ));
    h.push_str(&stat(total_reviews.to_string(), t!("study-report-reviews")));
    h.push_str(&stat(
        (counts.due + counts.learning).to_string(),
        t!("study-report-due-today"),
    ));
    h.push_str(&stat(counts.missed.to_string(), t!("study-report-missed")));
    h.push_str("</section>\n");

    let heading = |text: String| format!("<h2>{}</h2>\n", esc(&text));
    let empty = |text: String| format!("<p class=\"note\">{}</p>\n", esc(&text));
    h.push_str(&heading(t!("study-report-weeks")));
    h.push_str("<div class=\"panel\">");
    h.push_str(&heatmap(&days, today));
    let _ = write!(h, "<div class=\"legend\">{}", esc(&t!("study-report-less")));
    for c in HEAT {
        let _ = write!(h, "<i style=\"background:{c}\"></i>");
    }
    let _ = writeln!(h, "{}</div></div>", esc(&t!("study-report-more")));

    h.push_str(&heading(t!("study-report-topics")));
    if maps.is_empty() {
        h.push_str(&empty(t!("study-report-no-topics")));
    } else {
        let _ = writeln!(
            h,
            "<div class=\"panel\"><table><thead><tr><th>{}</th><th class=\"n\">{}</th>\
<th class=\"n\">{}</th><th class=\"n\">{}</th><th class=\"n\">{}</th>\
<th>{}</th></tr></thead><tbody>",
            esc(&t!("study-report-topic")),
            esc(&t!("study-report-ideas")),
            esc(&t!("study-report-solid")),
            esc(&t!("study-mark-due")),
            esc(&t!("study-report-practised")),
            esc(&t!("study-report-last")),
        );
        for m in &maps {
            let s = strengths.get(&m.slug).copied().unwrap_or_default();
            let _ = writeln!(
                h,
                "<tr><td>{}</td><td class=\"n\">{}</td><td class=\"n\">{}</td><td class=\"n\">{}</td><td class=\"n\">{}</td><td>{}</td></tr>",
                esc(&m.title),
                s.claims,
                s.solid,
                s.due + s.learning,
                m.practice.len(),
                esc(last.get(&m.slug).map_or("—", String::as_str)),
            );
        }
        h.push_str("</tbody></table></div>\n");
    }

    let waiting: Vec<&review::Next> = queue.iter().filter(|n| !n.is_new).collect();
    if !waiting.is_empty() {
        h.push_str(&heading(t!("study-memory-due")));
        h.push_str("<div class=\"panel\"><table><tbody>\n");
        for n in waiting.iter().take(12) {
            let claim = if n.item.claim_text.is_empty() {
                &n.item.cues[n.cue].question
            } else {
                &n.item.claim_text
            };
            let _ = writeln!(
                h,
                "<tr><td>{}</td><td>{}</td></tr>",
                esc(&n.item.map_title),
                esc(claim)
            );
        }
        if waiting.len() > 12 {
            let _ = writeln!(
                h,
                "<tr><td colspan=\"2\" class=\"note\">{}</td></tr>",
                esc(&t!("study-report-and-more", count = waiting.len() - 12))
            );
        }
        h.push_str("</tbody></table></div>\n");
    }

    h.push_str(&heading(t!("study-report-recent")));
    if sessions.is_empty() {
        h.push_str(&empty(t!("study-report-no-sessions")));
    } else {
        let _ = writeln!(
            h,
            "<div class=\"panel\"><table><thead><tr><th>{}</th><th>{}</th><th>{}</th></tr></thead><tbody>",
            esc(&t!("study-report-when")),
            esc(&t!("study-report-kind")),
            esc(&t!("study-report-topic")),
        );
        for s in sessions.iter().take(12) {
            let _ = writeln!(
                h,
                "<tr><td>{}</td><td>{}</td><td>{}</td></tr>",
                esc(&ymd(review::local_date(s.started_at))),
                esc(&kind_label(&s.kind)),
                esc(&s.topic),
            );
        }
        h.push_str("</tbody></table></div>\n");
    }

    let _ = write!(
        h,
        "<footer>{}</footer>\n</main>\n</body>\n</html>\n",
        esc(&t!(
            "study-report-made",
            learning = counts.learning,
            due = counts.due,
            new = counts.new
        ))
    );
    h
}

/// Write today's report to `reports/<yyyy-mm-dd>.html` in the study folder; its path.
pub fn write_report(dir: &Path, learner: &str, now_ms: i64) -> std::io::Result<PathBuf> {
    let path = dir
        .join("reports")
        .join(format!("{}.html", ymd(review::local_date(now_ms))));
    review::write_atomic(&path, report_html(dir, learner, now_ms).as_bytes())?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{Local, TimeZone};

    fn temp() -> PathBuf {
        std::env::temp_dir().join(format!("trek-study-{}", uuid::Uuid::new_v4()))
    }

    fn noon(date: NaiveDate) -> i64 {
        Local
            .from_local_datetime(&date.and_hms_opt(12, 0, 0).unwrap())
            .single()
            .unwrap()
            .timestamp_millis()
    }

    fn date(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    fn sessions(dir: &Path, at: &[(i64, &str, &str)]) {
        let all: Vec<serde_json::Value> = at
            .iter()
            .enumerate()
            .map(|(i, (t, kind, topic))| {
                serde_json::json!({"thread": format!("t{i}"), "kind": kind, "topic": topic, "started_at": t})
            })
            .collect();
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(dir.join("sessions.json"), serde_json::to_vec(&all).unwrap()).unwrap();
    }

    #[test]
    fn activity_and_streak_by_local_day() {
        let dir = temp();
        let today = date(2026, 12, 4);
        sessions(
            &dir,
            &[
                (noon(today - Duration::days(1)), "learn", "A"),
                (noon(today - Duration::days(2)), "quiz", "B"),
                (noon(today - Duration::days(9)), "learn", "old"),
            ],
        );
        std::fs::create_dir_all(dir.join("map")).unwrap();
        std::fs::write(
            dir.join("map/t.md"),
            "# T\n\n## Cards\n- **c1** Q: q A: a\n\n## Practice\n- 2026-12-01 · c1 · solved\n- 2026-12-03 · c1 · not yet\n",
        )
        .unwrap();
        review::rate(
            &dir,
            "t#c1",
            0,
            review::Rating::Good,
            noon(today - Duration::days(3)),
        )
        .unwrap();

        let now = noon(today);
        let days = activity(&dir, 7, now);
        assert_eq!(days.len(), 7);
        assert_eq!(days[0].date, "2026-11-28");
        assert_eq!(days[6].date, "2026-12-04");
        let by = |d: &str| days.iter().find(|x| x.date == d).unwrap().clone();
        assert_eq!(by("2026-12-03").sessions, 1);
        assert_eq!(by("2026-12-03").practised, 1);
        assert_eq!(by("2026-12-02").sessions, 1);
        assert_eq!(by("2026-12-01").reviews, 1);
        assert_eq!(by("2026-12-01").practised, 1);
        assert_eq!(by("2026-12-04").total(), 0);
        // Nothing yet today: the streak counts back from yesterday, three days.
        assert_eq!(streak(&days), 3);
        assert!(activity(&dir, 0, now).is_empty());

        let day = |n: u32| Day {
            date: String::new(),
            sessions: n,
            ..Day::default()
        };
        assert_eq!(streak(&[day(1), day(0), day(1), day(1)]), 2);
        assert_eq!(streak(&[day(1), day(0), day(0)]), 0);
        assert_eq!(streak(&[]), 0);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn strengths_count_each_map() {
        let dir = temp();
        std::fs::create_dir_all(dir.join("map")).unwrap();
        std::fs::write(
            dir.join("map/t.md"),
            "# T\n\n## Claims\n- **c1** One.\n- **c2** Two.\n- **c3** Three.\n\n## Cards\n- **c1** Q: q1 A: a1\n- **c2** Q: q2 A: a2\n",
        )
        .unwrap();
        std::fs::write(dir.join("map/u.md"), "# U\n\n## Claims\n- **c1** Only.\n").unwrap();
        let t0 = noon(date(2026, 12, 1));
        review::rate(&dir, "t#c1", 0, review::Rating::Easy, t0).unwrap();
        let s = strengths(&dir, t0 + 60_000);
        assert_eq!(
            s["t"],
            Strength {
                claims: 3,
                with_cards: 2,
                solid: 1,
                due: 0,
                learning: 0,
                new: 1
            }
        );
        assert_eq!(s["u"].claims, 1);
        assert_eq!(s["u"].with_cards, 0);
        // Weeks later it's due.
        assert_eq!(strengths(&dir, t0 + 60 * 86_400_000)["t"].due, 1);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn report_escapes_and_writes() {
        let dir = temp();
        std::fs::create_dir_all(dir.join("map")).unwrap();
        std::fs::write(
            dir.join("map/x.md"),
            "# <script>alert(1)</script> & co\n\n## Claims\n- **c1** <script>bad()</script>\n\n## Cards\n- **c1** Q: q A: a\n\n## Practice\n- 2026-12-02 · c1 · solved\n",
        )
        .unwrap();
        let now = noon(date(2026, 12, 4));
        // In learning, ready: listed as due, its claim escaped.
        review::rate(&dir, "x#c1", 0, review::Rating::Again, now - 3_600_000).unwrap();
        sessions(&dir, &[(now - 3_600_000, "practice", "<b>Topic</b>")]);
        let html = report_html(&dir, "Sam \"O'Neil\"", now);
        assert!(!html.contains("<script>"));
        assert!(html.contains("&lt;script&gt;alert(1)&lt;/script&gt; &amp; co"));
        assert!(html.contains("&lt;b&gt;Topic&lt;/b&gt;"));
        assert!(html.contains("&lt;script&gt;bad()&lt;/script&gt;"));
        assert!(html.contains("Sam &quot;O&#39;Neil&quot;"));
        assert!(html.contains("<td>Practice</td>"));
        assert!(html.contains("2026-12-02"));
        assert!(html.contains("<svg"));
        assert!(!html.to_ascii_lowercase().contains("orange"));
        let path = write_report(&dir, "Sam", now).unwrap();
        assert!(path.ends_with(Path::new("reports").join("2026-12-04.html")));
        assert!(
            std::fs::read_to_string(&path)
                .unwrap()
                .starts_with("<!doctype html>")
        );
        let _ = std::fs::remove_dir_all(dir);
    }
}
