//! Review: spaced repetition over the cards in the concept maps, and the bank of keyed quiz
//! questions the learner got wrong. Trek does the arithmetic here; the tutor writes the cards.
//!
//! The unit of scheduling is the claim, not the card: each claim (`<map slug>#<claim id>`) holds
//! one or more cues (the map's `## Cards` lines), different ways of asking for the same thing. A
//! review shows one cue, the learner rates their recall, and the claim's memory state moves on by
//! FSRS-6. Which cue comes up is a weighted draw that favours the ones last rated poorly; during
//! learning the same cue stays until the claim graduates.
//!
//! Trek's own record lives in the study folder: `review.json` (memory states, the last rating of
//! each cue, a log of every review and how many new claims were started each day) and `bank.json`
//! (missed questions, on a simpler SM-2 schedule). Both are written whole: a temporary file, then
//! a rename.

use crate::unread_file;
use chrono::{Duration, Local, NaiveDate, TimeZone};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use trek_i18n::{Said, said};

/// What the study folder's `.gitignore` should list for this module's files (Trek's own records,
/// rewritten on every review, and generated output).
pub const IGNORED: &[&str] = &["review.json", "bank.json", "reports/", "study.ics"];

/// The retention a review aims for unless the learner changes it.
pub const DEFAULT_RETENTION: f64 = 0.9;
/// New claims a day, per map, unless the learner changes it.
pub const DEFAULT_NEW_PER_DAY: u32 = 20;
/// The hour (local) a study day starts: a review at 1 a.m. still counts for the day before.
pub const DAY_START_HOUR: u32 = 4;

const MINUTE_MS: i64 = 60_000;
const DAY_MS: i64 = 86_400_000;
/// Learning steps for a new claim: 1 minute, then 10.
const LEARNING_STEPS: [i64; 2] = [MINUTE_MS, 10 * MINUTE_MS];
/// The relearning step after a lapse: 10 minutes.
const RELEARNING_STEPS: [i64; 1] = [10 * MINUTE_MS];
const MAX_INTERVAL_DAYS: f64 = 36_500.0;
const MIN_STABILITY: f64 = 0.01;

// ---------------------------------------------------------------------------------------------
// FSRS-6
//
// The Free Spaced Repetition Scheduler, version 6 (FSRS-6, open-spaced-repetition, MIT), written
// here from its published formulas with its default parameters. Deterministic: no fuzz on the
// intervals, so the same history always gives the same schedule.
// ---------------------------------------------------------------------------------------------

/// FSRS-6's default parameters, w0 … w20.
const W: [f64; 21] = [
    0.212, 1.2931, 2.3065, 8.2956, 6.4133, 0.8334, 3.0194, 0.001, 1.8722, 0.1666, 0.796, 1.4835,
    0.0614, 0.2629, 1.6483, 0.6014, 1.8729, 0.5425, 0.0912, 0.0658, 0.1542,
];

/// F in R(t, S) = (1 + F·t/S)^(−w20), chosen so that R(S, S) = 0.9.
fn factor() -> f64 {
    0.9f64.powf(-1.0 / W[20]) - 1.0
}

/// The chance of recalling something of stability `s` days after `t` days.
fn forgetting_curve(t: f64, s: f64) -> f64 {
    (1.0 + factor() * t / s.max(MIN_STABILITY)).powf(-W[20])
}

/// The whole days until recall falls to `retention`, at least a day and at most a hundred years.
fn interval_days(s: f64, retention: f64) -> i64 {
    let retention = retention.clamp(0.5, 0.999);
    let days = s / factor() * (retention.powf(-1.0 / W[20]) - 1.0);
    days.round().clamp(1.0, MAX_INTERVAL_DAYS) as i64
}

/// A grade as FSRS counts it: Again 1 … Easy 4.
fn g(rating: Rating) -> f64 {
    f64::from(rating.key())
}

fn initial_stability(rating: Rating) -> f64 {
    W[rating.key() as usize - 1].max(MIN_STABILITY)
}

/// D0(G) = w4 − e^(w5·(G−1)) + 1, unclamped (the mean reversion target uses it so).
fn d0(grade: f64) -> f64 {
    W[4] - (W[5] * (grade - 1.0)).exp() + 1.0
}

fn initial_difficulty(rating: Rating) -> f64 {
    d0(g(rating)).clamp(1.0, 10.0)
}

/// The difficulty after a review: a step by the grade, damped linearly as it nears 10, then a
/// little reversion to D0(Easy).
fn next_difficulty(d: f64, rating: Rating) -> f64 {
    let delta = -W[6] * (g(rating) - 3.0);
    let damped = d + delta * (10.0 - d) / 9.0;
    (W[7] * d0(4.0) + (1.0 - W[7]) * damped).clamp(1.0, 10.0)
}

/// Stability after a successful recall at retrievability `r`.
fn success_stability(d: f64, s: f64, r: f64, rating: Rating) -> f64 {
    let hard = if rating == Rating::Hard { W[15] } else { 1.0 };
    let easy = if rating == Rating::Easy { W[16] } else { 1.0 };
    let gain = W[8].exp() * (11.0 - d) * s.powf(-W[9]) * ((W[10] * (1.0 - r)).exp() - 1.0);
    s * (1.0 + gain * hard * easy)
}

/// Stability after a lapse, never more than before it.
fn lapse_stability(d: f64, s: f64, r: f64) -> f64 {
    let after = W[11] * d.powf(-W[12]) * ((s + 1.0).powf(W[13]) - 1.0) * (W[14] * (1.0 - r)).exp();
    after.min(s).max(MIN_STABILITY)
}

/// Stability after a review the same day as the last: S·e^(w17·(G−3+w18))·S^(−w19), never lower
/// for Good or Easy.
fn short_term_stability(s: f64, rating: Rating) -> f64 {
    let mut inc = (W[17] * (g(rating) - 3.0 + W[18])).exp() * s.powf(-W[19]);
    if rating >= Rating::Good {
        inc = inc.max(1.0);
    }
    (s * inc).max(MIN_STABILITY)
}

/// How the learner rates their recall of a card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Rating {
    Again,
    Hard,
    Good,
    Easy,
}

impl Rating {
    pub const ALL: [Rating; 4] = [Rating::Again, Rating::Hard, Rating::Good, Rating::Easy];

    /// The rating a key (or stored number) stands for: 1 Again … 4 Easy.
    pub fn from_key(key: u8) -> Option<Rating> {
        match key {
            1 => Some(Rating::Again),
            2 => Some(Rating::Hard),
            3 => Some(Rating::Good),
            4 => Some(Rating::Easy),
            _ => None,
        }
    }

    /// 1 Again … 4 Easy.
    pub fn key(self) -> u8 {
        match self {
            Rating::Again => 1,
            Rating::Hard => 2,
            Rating::Good => 3,
            Rating::Easy => 4,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Rating::Again => "Again",
            Rating::Hard => "Hard",
            Rating::Good => "Good",
            Rating::Easy => "Easy",
        }
    }
}

/// Where a claim is in its schedule.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Phase {
    /// Never reviewed.
    #[default]
    New,
    /// Going through the learning steps (minutes apart).
    Learning,
    /// Graduated: days apart.
    Review,
    /// Forgotten after graduating: back through a short step.
    Relearning,
}

/// A claim's memory state.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    pub phase: Phase,
    /// Which learning or relearning step it's on.
    pub step: u8,
    /// Days until recall falls to 90%.
    pub stability: f64,
    /// 1 (easy) … 10 (hard).
    pub difficulty: f64,
    pub due_ms: i64,
    pub last_ms: i64,
    pub reps: u32,
    pub lapses: u32,
}

/// The chance of recalling the claim at `now_ms`: 0 for a new one, 1 straight after a review,
/// falling along FSRS's forgetting curve from there.
pub fn retrievability(state: &State, now_ms: i64) -> f64 {
    if state.phase == Phase::New || state.stability <= 0.0 {
        return 0.0;
    }
    let t = (now_ms - state.last_ms).max(0) as f64 / DAY_MS as f64;
    forgetting_curve(t, state.stability)
}

/// The delay for Hard on learning step `k`: halfway between the first two steps on the first
/// (Anki's rule), half as long again when there's only one step, else the step repeated.
fn hard_delay(steps: &[i64], k: usize) -> i64 {
    match (k, steps.len()) {
        (0, 1) => steps[0] * 3 / 2,
        (0, _) => (steps[0] + steps[1]) / 2,
        _ => steps[k.min(steps.len() - 1)],
    }
}

/// What each rating would make of `state` at `now_ms`.
fn outcomes(state: &State, now_ms: i64, retention: f64) -> [State; 4] {
    let base = State {
        last_ms: now_ms,
        reps: state.reps + 1,
        ..*state
    };
    let mut out = [base; 4];
    match state.phase {
        Phase::New => {
            for (o, rating) in out.iter_mut().zip(Rating::ALL) {
                o.stability = initial_stability(rating);
                o.difficulty = initial_difficulty(rating);
            }
            learning(
                &mut out,
                &LEARNING_STEPS,
                0,
                Phase::Learning,
                now_ms,
                retention,
            );
        }
        Phase::Learning | Phase::Relearning => {
            let steps: &[i64] = if state.phase == Phase::Learning {
                &LEARNING_STEPS
            } else {
                &RELEARNING_STEPS
            };
            let t = (now_ms - state.last_ms).max(0) as f64 / DAY_MS as f64;
            let r = retrievability(state, now_ms);
            for (o, rating) in out.iter_mut().zip(Rating::ALL) {
                o.stability = if t < 1.0 {
                    short_term_stability(state.stability, rating)
                } else if rating == Rating::Again {
                    lapse_stability(state.difficulty, state.stability, r)
                } else {
                    success_stability(state.difficulty, state.stability, r, rating)
                };
                o.difficulty = next_difficulty(state.difficulty, rating);
            }
            let k = usize::from(state.step).min(steps.len() - 1);
            learning(&mut out, steps, k, state.phase, now_ms, retention);
        }
        Phase::Review => {
            let t = (now_ms - state.last_ms).max(0) as f64 / DAY_MS as f64;
            let r = retrievability(state, now_ms);
            for (o, rating) in out.iter_mut().zip(Rating::ALL) {
                o.stability = if t < 1.0 {
                    short_term_stability(state.stability, rating)
                } else if rating == Rating::Again {
                    lapse_stability(state.difficulty, state.stability, r)
                } else {
                    success_stability(state.difficulty, state.stability, r, rating)
                };
                o.difficulty = next_difficulty(state.difficulty, rating);
            }
            // Again: a lapse, back through relearning.
            out[0].phase = Phase::Relearning;
            out[0].step = 0;
            out[0].lapses = state.lapses + 1;
            out[0].due_ms = now_ms + RELEARNING_STEPS[0];
            // Hard ≤ Good < Easy, in whole days.
            let mut hard = interval_days(out[1].stability, retention);
            let mut good = interval_days(out[2].stability, retention);
            let mut easy = interval_days(out[3].stability, retention);
            hard = hard.min(good);
            good = good.max(hard + 1);
            easy = easy.max(good + 1);
            for (o, days) in out[1..].iter_mut().zip([hard, good, easy]) {
                o.phase = Phase::Review;
                o.step = 0;
                o.due_ms = now_ms + days * DAY_MS;
            }
        }
    }
    out
}

/// Again, Hard, Good and Easy on learning step `k` of `steps` (stability and difficulty already
/// set): Again back to the first step, Hard repeats, Good on to the next step or graduates, Easy
/// graduates.
fn learning(
    out: &mut [State; 4],
    steps: &[i64],
    k: usize,
    phase: Phase,
    now_ms: i64,
    retention: f64,
) {
    out[0].phase = phase;
    out[0].step = 0;
    out[0].due_ms = now_ms + steps[0];
    out[1].phase = phase;
    out[1].step = k as u8;
    out[1].due_ms = now_ms + hard_delay(steps, k);
    let good_days = if k + 1 < steps.len() {
        out[2].phase = phase;
        out[2].step = (k + 1) as u8;
        out[2].due_ms = now_ms + steps[k + 1];
        0
    } else {
        let days = interval_days(out[2].stability, retention);
        out[2].phase = Phase::Review;
        out[2].step = 0;
        out[2].due_ms = now_ms + days * DAY_MS;
        days
    };
    let easy_days = interval_days(out[3].stability, retention).max(good_days + 1);
    out[3].phase = Phase::Review;
    out[3].step = 0;
    out[3].due_ms = now_ms + easy_days * DAY_MS;
}

/// The state after rating a review of `state` at `now_ms`, aiming for `retention`.
pub fn schedule(state: &State, rating: Rating, now_ms: i64, retention: f64) -> State {
    outcomes(state, now_ms, retention)[usize::from(rating.key() - 1)]
}

/// How long until the claim comes back for each rating (Again, Hard, Good, Easy), in ms: what
/// the rating buttons show.
pub fn preview(state: &State, now_ms: i64, retention: f64) -> [i64; 4] {
    outcomes(state, now_ms, retention).map(|o| o.due_ms - now_ms)
}

/// A delay as a button shows it: "1m", "10m", "5h", "3d", "2mo", "1.2y".
pub fn interval_label(ms: i64) -> Said {
    let minutes = (ms as f64 / MINUTE_MS as f64).round().max(1.0);
    if minutes < 60.0 {
        return said!("time-minutes", count = minutes as i64);
    }
    let hours = (minutes / 60.0).round();
    if hours < 24.0 {
        return said!("time-hours", count = hours as i64);
    }
    let days = (ms as f64 / DAY_MS as f64).round();
    if days < 30.0 {
        return said!("time-days", count = days as i64);
    }
    if days < 365.0 {
        return said!(
            "study-interval-months",
            count = (days / 30.0).round().clamp(1.0, 11.0) as i64
        );
    }
    let years = days / 365.0;
    if years < 10.0 {
        let tenths = (years * 10.0).round() as i64;
        if tenths % 10 == 0 {
            said!("study-interval-years", count = tenths / 10)
        } else {
            said!(
                "study-interval-years-tenths",
                years = tenths / 10,
                tenths = tenths % 10
            )
        }
    } else {
        said!("study-interval-years", count = years.round() as i64)
    }
}

// ---------------------------------------------------------------------------------------------
// Dates
// ---------------------------------------------------------------------------------------------

fn local(ms: i64) -> chrono::DateTime<Local> {
    chrono::DateTime::from_timestamp_millis(ms)
        .unwrap_or_default()
        .with_timezone(&Local)
}

/// The local calendar date at `ms`.
pub(super) fn local_date(ms: i64) -> NaiveDate {
    local(ms).date_naive()
}

/// The study day `ms` falls in: the local date, with days starting at 04:00.
pub(super) fn study_date(ms: i64) -> NaiveDate {
    (local(ms).naive_local() - Duration::hours(i64::from(DAY_START_HOUR))).date()
}

/// The study day at `ms`, as `yyyy-mm-dd`.
pub fn study_day(ms: i64) -> String {
    study_date(ms).format("%Y-%m-%d").to_string()
}

/// When study day `date` starts (04:00 local), in ms.
pub(super) fn day_start_ms(date: NaiveDate) -> i64 {
    let at = date.and_hms_opt(DAY_START_HOUR, 0, 0).unwrap_or_default();
    match Local.from_local_datetime(&at) {
        chrono::LocalResult::Single(t) => t.timestamp_millis(),
        chrono::LocalResult::Ambiguous(t, _) => t.timestamp_millis(),
        // 04:00 skipped by a clock change: an hour later is the same instant as 03:00 would be.
        chrono::LocalResult::None => Local
            .from_local_datetime(&(at + Duration::hours(1)))
            .earliest()
            .map_or_else(|| at.and_utc().timestamp_millis(), |t| t.timestamp_millis()),
    }
}

/// When the study day `now_ms` falls in ends.
pub(super) fn day_end_ms(now_ms: i64) -> i64 {
    day_start_ms(study_date(now_ms) + Duration::days(1))
}

/// Write `bytes` to `path` whole: a temporary file beside it, then a rename.
pub(super) fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(tmp, path)
}

// ---------------------------------------------------------------------------------------------
// The maps' cards
// ---------------------------------------------------------------------------------------------

/// One way of asking for a claim: a line of a map's `## Cards`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cue {
    pub question: String,
    pub answer: String,
}

/// A claim with cards: what Review schedules.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    /// `<map slug>#<claim id>`.
    pub id: String,
    pub map: PathBuf,
    pub map_title: String,
    pub claim: String,
    /// The claim as `## Claims` states it (empty when it isn't listed there).
    pub claim_text: String,
    pub cues: Vec<Cue>,
}

impl Item {
    /// The map's slug: the deck this item counts against.
    pub fn deck(&self) -> &str {
        self.id.split('#').next().unwrap_or("")
    }
}

/// What this module reads of a concept map.
#[derive(Debug, Clone, Default)]
pub(super) struct MapFile {
    pub slug: String,
    pub path: PathBuf,
    pub title: String,
    /// `(id, text)` in the order listed.
    pub claims: Vec<(String, String)>,
    /// `(claim id, cue)` in the order listed.
    pub cards: Vec<(String, Cue)>,
    /// `(yyyy-mm-dd, claim ids)` per `## Practice` line.
    pub practice: Vec<(String, Vec<String>)>,
}

/// Every map in `dir/map`, by slug.
pub(super) fn maps(dir: &Path) -> Vec<MapFile> {
    let Ok(entries) = std::fs::read_dir(dir.join("map")) else {
        return vec![];
    };
    let mut out: Vec<MapFile> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("md")) && p.is_file())
        .filter_map(|p| {
            let slug = p.file_stem()?.to_string_lossy().into_owned();
            let text = std::fs::read_to_string(&p).ok()?;
            let mut map = parse_map(&text, &slug);
            map.path = p;
            Some(map)
        })
        .collect();
    out.sort_by(|a, b| a.slug.cmp(&b.slug));
    out
}

/// A bullet line's text, if `line` is one.
fn bullet(line: &str) -> Option<&str> {
    let t = line.trim_start();
    t.strip_prefix("- ")
        .or_else(|| t.strip_prefix("* "))
        .map(str::trim)
}

/// `**c1** rest` → `("c1", "rest")`.
fn bold_id(text: &str) -> Option<(&str, &str)> {
    let rest = text.strip_prefix("**")?;
    let end = rest.find("**")?;
    let id = rest[..end].trim();
    (!id.is_empty()).then(|| (id, rest[end + 2..].trim()))
}

/// A claim's text without its `(needs …)` and `[from: …]` suffixes.
fn claim_text(text: &str) -> String {
    let mut t = text.trim_end();
    loop {
        if t.ends_with(']')
            && let Some(i) = t.rfind("[from:")
        {
            t = t[..i].trim_end();
        } else if t.ends_with(')')
            && let Some(i) = t.rfind("(needs")
        {
            t = t[..i].trim_end();
        } else {
            return t.to_string();
        }
    }
}

/// `Q: … A: …` → the cue.
fn cue(text: &str) -> Option<Cue> {
    let text = text.trim();
    let body = text
        .strip_prefix("Q:")
        .or_else(|| text.strip_prefix("q:"))
        .unwrap_or(text);
    let i = body.find(" A:")?;
    let question = body[..i].trim();
    let answer = body[i + 3..].trim();
    (!question.is_empty() && !answer.is_empty()).then(|| Cue {
        question: question.to_string(),
        answer: answer.to_string(),
    })
}

pub(super) fn parse_map(text: &str, slug: &str) -> MapFile {
    #[derive(PartialEq)]
    enum Section {
        Other,
        Claims,
        Cards,
        Practice,
    }
    let mut map = MapFile {
        slug: slug.to_string(),
        title: slug.to_string(),
        ..MapFile::default()
    };
    let mut titled = false;
    let mut section = Section::Other;
    for line in text.lines() {
        if let Some(h) = line.strip_prefix("## ") {
            section = match h.trim().to_ascii_lowercase().as_str() {
                "claims" => Section::Claims,
                "cards" => Section::Cards,
                "practice" => Section::Practice,
                _ => Section::Other,
            };
            continue;
        }
        if let Some(h) = line.strip_prefix("# ") {
            if !titled && !h.trim().is_empty() {
                map.title = h.trim().to_string();
                titled = true;
            }
            continue;
        }
        let Some(b) = bullet(line) else { continue };
        match section {
            Section::Claims => {
                if let Some((id, rest)) = bold_id(b) {
                    map.claims.push((id.to_string(), claim_text(rest)));
                }
            }
            Section::Cards => {
                if let Some((id, rest)) = bold_id(b)
                    && let Some(c) = cue(rest)
                {
                    map.cards.push((id.to_string(), c));
                }
            }
            Section::Practice => {
                let mut fields = b.split('·').map(str::trim);
                let date = fields.next().unwrap_or("");
                if NaiveDate::parse_from_str(date, "%Y-%m-%d").is_ok() {
                    let claims = fields
                        .next()
                        .unwrap_or("")
                        .split(',')
                        .map(|c| c.trim().to_string())
                        .filter(|c| !c.is_empty())
                        .collect();
                    map.practice.push((date.to_string(), claims));
                }
            }
            Section::Other => {}
        }
    }
    map
}

fn map_items(map: &MapFile) -> Vec<Item> {
    // Claims in the order `## Claims` lists them; any carded claim it doesn't list after.
    let mut order: Vec<&str> = map.claims.iter().map(|(id, _)| id.as_str()).collect();
    for (id, _) in &map.cards {
        if !order.contains(&id.as_str()) {
            order.push(id);
        }
    }
    order
        .into_iter()
        .filter_map(|claim| {
            let cues: Vec<Cue> = map
                .cards
                .iter()
                .filter(|(id, _)| id == claim)
                .map(|(_, c)| c.clone())
                .collect();
            if cues.is_empty() {
                return None;
            }
            Some(Item {
                id: format!("{}#{claim}", map.slug),
                map: map.path.clone(),
                map_title: map.title.clone(),
                claim: claim.to_string(),
                claim_text: map
                    .claims
                    .iter()
                    .find(|(id, _)| id == claim)
                    .map(|(_, t)| t.clone())
                    .unwrap_or_default(),
                cues,
            })
        })
        .collect()
}

/// Every claim with cards in the folder's maps, map by map in the order each map lists them.
pub fn items(dir: &Path) -> Vec<Item> {
    maps(dir).iter().flat_map(map_items).collect()
}

// ---------------------------------------------------------------------------------------------
// review.json
// ---------------------------------------------------------------------------------------------

/// One review, as logged.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Logged {
    pub at_ms: i64,
    pub item: String,
    /// Which cue was shown.
    pub cue: usize,
    /// 1 Again … 4 Easy.
    pub rating: u8,
}

/// Trek's record of reviews: `review.json` in the study folder.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Store {
    pub version: u32,
    /// The chance of recall a review is scheduled for (0.7 … 0.99).
    pub retention: f64,
    /// New claims a day, per map.
    pub new_per_day: u32,
    /// By item id.
    pub states: BTreeMap<String, State>,
    /// Each cue's last rating (1 … 4), by `<item>/<cue index>`.
    pub cue_last: BTreeMap<String, u8>,
    pub log: Vec<Logged>,
    /// New claims started, by study day (`yyyy-mm-dd`), then by deck (map slug).
    pub introduced: BTreeMap<String, BTreeMap<String, u32>>,
}

impl Default for Store {
    fn default() -> Self {
        Store {
            version: 1,
            retention: DEFAULT_RETENTION,
            new_per_day: DEFAULT_NEW_PER_DAY,
            states: BTreeMap::new(),
            cue_last: BTreeMap::new(),
            log: vec![],
            introduced: BTreeMap::new(),
        }
    }
}

fn store_file(dir: &Path) -> PathBuf {
    dir.join("review.json")
}

impl Store {
    /// The record in `dir`, as far as it can be read; an empty one when there's none.
    pub fn load(dir: &Path) -> Store {
        unread_file::read(&store_file(dir), super::YOURS)
    }

    pub fn save(&self, dir: &Path) -> std::io::Result<()> {
        unread_file::may_save(&store_file(dir))?;
        let json = serde_json::to_vec_pretty(self).map_err(std::io::Error::other)?;
        write_atomic(&store_file(dir), &json)
    }

    /// How many new claims `deck` can still start on the study day at `now_ms`.
    fn new_left(&self, deck: &str, now_ms: i64) -> u32 {
        let used = self
            .introduced
            .get(&study_day(now_ms))
            .and_then(|d| d.get(deck))
            .copied()
            .unwrap_or(0);
        self.new_per_day.saturating_sub(used)
    }
}

/// Set the retention reviews aim for (kept within 0.7 … 0.99).
pub fn set_retention(dir: &Path, retention: f64) -> std::io::Result<()> {
    let mut store = Store::load(dir);
    store.retention = if retention.is_finite() {
        retention.clamp(0.7, 0.99)
    } else {
        DEFAULT_RETENTION
    };
    store.save(dir)
}

/// Set how many new claims a day each map may start.
pub fn set_new_per_day(dir: &Path, new_per_day: u32) -> std::io::Result<()> {
    let mut store = Store::load(dir);
    store.new_per_day = new_per_day;
    store.save(dir)
}

// ---------------------------------------------------------------------------------------------
// The queue
// ---------------------------------------------------------------------------------------------

/// The next thing to review.
#[derive(Debug, Clone, PartialEq)]
pub struct Next {
    pub item: Item,
    /// Which cue to show.
    pub cue: usize,
    pub state: State,
    pub is_new: bool,
}

/// What's waiting.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Counts {
    /// Learning and relearning claims ready now.
    pub learning: usize,
    /// Graduated claims due this study day.
    pub due: usize,
    /// New claims still allowed today.
    pub new: usize,
    /// Missed questions due from the bank.
    pub missed: usize,
}

/// FNV-1a over `parts`, finished with SplitMix64: a stable seed (unlike std's hasher).
fn seed(parts: &[&str]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for part in parts {
        for b in part.bytes().chain([0xff]) {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    h = h.wrapping_add(0x9e37_79b9_7f4a_7c15);
    h = (h ^ (h >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    h = (h ^ (h >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    h ^ (h >> 31)
}

/// A weighted draw: the index whose share of the total `seed` lands in.
fn pick(weights: &[u32], seed: u64) -> usize {
    let total: u64 = weights.iter().map(|&w| u64::from(w)).sum();
    if total == 0 {
        return 0;
    }
    let mut at = seed % total;
    for (i, &w) in weights.iter().enumerate() {
        if at < u64::from(w) {
            return i;
        }
        at -= u64::from(w);
    }
    weights.len() - 1
}

/// A cue's weight in the draw by its last rating: Again 4, Hard 3, Good 2, Easy 1, untried 3.
fn cue_weight(last: Option<u8>) -> u32 {
    match last {
        Some(1) => 4,
        Some(2) => 3,
        Some(3) => 2,
        Some(4) => 1,
        _ => 3,
    }
}

/// Which cue of `item` to show: the same as last time while it's being learned, else a draw that
/// favours the cues last rated poorly, seeded by the item, the study day and its reviews so far.
fn choose_cue(
    item: &Item,
    state: &State,
    store: &Store,
    last_cue: Option<usize>,
    now_ms: i64,
) -> usize {
    let n = item.cues.len();
    if matches!(state.phase, Phase::Learning | Phase::Relearning)
        && let Some(c) = last_cue
        && c < n
    {
        return c;
    }
    let weights: Vec<u32> = (0..n)
        .map(|i| cue_weight(store.cue_last.get(&format!("{}/{i}", item.id)).copied()))
        .collect();
    let reps = state.reps.to_string();
    pick(&weights, seed(&[&item.id, &study_day(now_ms), &reps]))
}

fn build_queue(
    items: Vec<Item>,
    store: &Store,
    now_ms: i64,
    deck: Option<&str>,
) -> (Vec<Next>, Counts) {
    let end = day_end_ms(now_ms);
    let mut last_cue: HashMap<&str, usize> = HashMap::new();
    for l in &store.log {
        last_cue.insert(&l.item, l.cue);
    }
    let mut learning = vec![];
    let mut due = vec![];
    let mut new = vec![];
    let mut allowance: HashMap<String, u32> = HashMap::new();
    for item in items {
        if deck.is_some_and(|d| d != item.deck()) {
            continue;
        }
        let state = store.states.get(&item.id).copied().unwrap_or_default();
        match state.phase {
            Phase::Learning | Phase::Relearning if state.due_ms <= now_ms => {
                learning.push((item, state))
            }
            Phase::Review if state.due_ms < end => due.push((item, state)),
            Phase::New => {
                let left = allowance
                    .entry(item.deck().to_string())
                    .or_insert_with(|| store.new_left(item.deck(), now_ms));
                if *left > 0 {
                    *left -= 1;
                    new.push((item, state));
                }
            }
            _ => {}
        }
    }
    learning.sort_by_key(|(_, s)| s.due_ms);
    due.sort_by(|(a, sa), (b, sb)| {
        retrievability(sa, now_ms)
            .total_cmp(&retrievability(sb, now_ms))
            .then_with(|| a.id.cmp(&b.id))
    });
    let counts = Counts {
        learning: learning.len(),
        due: due.len(),
        new: new.len(),
        missed: 0,
    };
    let next = learning
        .into_iter()
        .chain(due)
        .chain(new)
        .map(|(item, state)| {
            let cue = choose_cue(
                &item,
                &state,
                store,
                last_cue.get(item.id.as_str()).copied(),
                now_ms,
            );
            Next {
                is_new: state.phase == Phase::New,
                item,
                cue,
                state,
            }
        })
        .collect();
    (next, counts)
}

/// What to review now, in order: learning and relearning claims that are ready, then claims due
/// this study day (the likeliest forgotten first), then new claims in map order, as many as each
/// map still allows today. Only `deck`'s claims (a map's slug) when given.
pub fn queue(dir: &Path, now_ms: i64, deck: Option<&str>) -> (Vec<Next>, Counts) {
    let store = Store::load(dir);
    let (next, mut counts) = build_queue(items(dir), &store, now_ms, deck);
    counts.missed = bank_due(dir, now_ms).len();
    (next, counts)
}

/// When the next learning or relearning claim comes back (after `now_ms`), if any: for "back in
/// 4 minutes" when the queue is empty for now.
pub fn next_learning_ms(dir: &Path, now_ms: i64) -> Option<i64> {
    let store = Store::load(dir);
    let ids: std::collections::HashSet<String> = items(dir).into_iter().map(|i| i.id).collect();
    store
        .states
        .iter()
        .filter(|(id, s)| {
            ids.contains(*id)
                && matches!(s.phase, Phase::Learning | Phase::Relearning)
                && s.due_ms > now_ms
        })
        .map(|(_, s)| s.due_ms)
        .min()
}

/// Rate a review of `item` (shown as cue `cue`) at `now_ms`: schedule it, remember the cue's
/// rating, log it, and count it against its map's new claims for the day if it was new.
pub fn rate(
    dir: &Path,
    item: &str,
    cue: usize,
    rating: Rating,
    now_ms: i64,
) -> std::io::Result<State> {
    let mut store = Store::load(dir);
    let before = store.states.get(item).copied().unwrap_or_default();
    if before.phase == Phase::New {
        let deck = item.split('#').next().unwrap_or("").to_string();
        *store
            .introduced
            .entry(study_day(now_ms))
            .or_default()
            .entry(deck)
            .or_default() += 1;
    }
    let after = schedule(&before, rating, now_ms, store.retention);
    store.states.insert(item.to_string(), after);
    store.cue_last.insert(format!("{item}/{cue}"), rating.key());
    store.log.push(Logged {
        at_ms: now_ms,
        item: item.to_string(),
        cue,
        rating: rating.key(),
    });
    store.save(dir)?;
    Ok(after)
}

/// How well a claim is held.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Memory {
    New,
    Learning,
    /// Due this study day.
    Due,
    /// Not due: the chance of recalling it now.
    Solid(f64),
}

/// Every claim with cards, by item id, and how well it's held at `now_ms`.
pub fn memory(dir: &Path, now_ms: i64) -> BTreeMap<String, Memory> {
    let store = Store::load(dir);
    let end = day_end_ms(now_ms);
    items(dir)
        .into_iter()
        .map(|item| {
            let state = store.states.get(&item.id).copied().unwrap_or_default();
            let m = match state.phase {
                Phase::New => Memory::New,
                Phase::Learning | Phase::Relearning => Memory::Learning,
                Phase::Review if state.due_ms < end => Memory::Due,
                Phase::Review => Memory::Solid(retrievability(&state, now_ms)),
            };
            (item.id, m)
        })
        .collect()
}

// ---------------------------------------------------------------------------------------------
// bank.json: missed questions (an SM-2 variant, after DeepTutor's question-bank practice)
// ---------------------------------------------------------------------------------------------

const RETRY_MS: i64 = 10 * MINUTE_MS;
const START_EASE: f64 = 2.5;

/// A keyed quiz question the learner got wrong, kept to retry.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Missed {
    /// The first 12 hex digits of the prompt's SHA-256.
    pub id: String,
    pub at_ms: i64,
    /// The thread it was asked in.
    pub thread: String,
    pub topic: String,
    /// The `trek-study` JSON, with its answer and explanation.
    pub question: serde_json::Value,
    pub interval_days: f64,
    pub ease: f64,
    pub due_ms: i64,
    /// Each retry: when, and whether it was right.
    pub tries: Vec<(i64, bool)>,
}

fn bank_file(dir: &Path) -> PathBuf {
    dir.join("bank.json")
}

fn load_bank(dir: &Path) -> Vec<Missed> {
    unread_file::read_list(&bank_file(dir), None, super::YOURS)
}

fn save_bank(dir: &Path, bank: &[Missed]) -> std::io::Result<()> {
    unread_file::may_save(&bank_file(dir))?;
    let json = serde_json::to_vec_pretty(bank).map_err(std::io::Error::other)?;
    write_atomic(&bank_file(dir), &json)
}

/// A question's prompt: its `prompt` (or `question`) text, else the whole JSON.
fn prompt_of(question: &serde_json::Value) -> String {
    ["prompt", "question"]
        .iter()
        .find_map(|k| question.get(k).and_then(|v| v.as_str()))
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|| question.to_string())
}

/// The bank id of a question: the first 12 hex digits of its prompt's SHA-256.
pub fn missed_id(question: &serde_json::Value) -> String {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(prompt_of(question).as_bytes());
    hex::encode(digest)[..12].to_string()
}

/// Keep a missed question to retry in 10 minutes. The same question missed again comes back in 10
/// minutes too, its tries kept.
pub fn record_miss(
    dir: &Path,
    thread: &str,
    topic: &str,
    question: serde_json::Value,
    now_ms: i64,
) -> std::io::Result<()> {
    let mut bank = load_bank(dir);
    let id = missed_id(&question);
    if let Some(m) = bank.iter_mut().find(|m| m.id == id) {
        m.due_ms = now_ms + RETRY_MS;
        m.interval_days = 0.0;
        m.at_ms = now_ms;
        m.question = question;
    } else {
        bank.push(Missed {
            id,
            at_ms: now_ms,
            thread: thread.to_string(),
            topic: topic.to_string(),
            question,
            interval_days: 0.0,
            ease: START_EASE,
            due_ms: now_ms + RETRY_MS,
            tries: vec![],
        });
    }
    save_bank(dir, &bank)
}

/// Every missed question in the bank, due first.
pub fn bank(dir: &Path) -> Vec<Missed> {
    let mut all = load_bank(dir);
    all.sort_by_key(|m| m.due_ms);
    all
}

/// The missed questions due at `now_ms`, the longest due first.
pub fn bank_due(dir: &Path, now_ms: i64) -> Vec<Missed> {
    let mut due: Vec<Missed> = load_bank(dir)
        .into_iter()
        .filter(|m| m.due_ms <= now_ms)
        .collect();
    due.sort_by_key(|m| m.due_ms);
    due
}

/// One retry's effect on `m`: wrong → back in 10 minutes, ease down 0.2 (not below 1.3); right →
/// 3 days if it's the first right since a miss, else the interval times the ease, ease up 0.05
/// (not above 3), at most a year.
fn retry_missed(m: &mut Missed, right: bool, now_ms: i64) {
    let after_miss = !m.tries.last().is_some_and(|&(_, r)| r);
    if right {
        m.interval_days = if after_miss || m.interval_days < 1.0 {
            3.0
        } else {
            (m.interval_days * m.ease).min(365.0)
        };
        m.ease = (m.ease + 0.05).min(3.0);
        m.due_ms = now_ms + (m.interval_days * DAY_MS as f64).round() as i64;
    } else {
        m.interval_days = RETRY_MS as f64 / DAY_MS as f64;
        m.ease = (m.ease - 0.2).max(1.3);
        m.due_ms = now_ms + RETRY_MS;
    }
    m.tries.push((now_ms, right));
}

/// Record a retry of missed question `id`.
pub fn retry(dir: &Path, id: &str, right: bool, now_ms: i64) -> std::io::Result<()> {
    let mut bank = load_bank(dir);
    let Some(m) = bank.iter_mut().find(|m| m.id == id) else {
        return Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            format!("no missed question {id}"),
        ));
    };
    retry_missed(m, right, now_ms);
    save_bank(dir, &bank)
}

// ---------------------------------------------------------------------------------------------
// Anki export
// ---------------------------------------------------------------------------------------------

/// A field for a tab-separated line: tabs and line breaks as spaces, runs of space as one.
fn tsv_field(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A tag: no spaces.
fn tag(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join("_")
}

fn json_text(v: Option<&serde_json::Value>) -> String {
    match v {
        Some(serde_json::Value::String(s)) => s.trim().to_string(),
        Some(serde_json::Value::Null) | None => String::new(),
        Some(serde_json::Value::Object(o)) => ["text", "label", "option"]
            .iter()
            .find_map(|k| o.get(*k).and_then(|v| v.as_str()))
            .unwrap_or("")
            .trim()
            .to_string(),
        Some(other) => other.to_string(),
    }
}

/// An option without the letter it may already carry ("B. …", "B) …").
fn unlettered(option: &str) -> &str {
    let b = option.as_bytes();
    if b.len() > 2 && b[0].is_ascii_alphabetic() && (b[1] == b'.' || b[1] == b')') && b[2] == b' ' {
        option[3..].trim_start()
    } else {
        option
    }
}

/// The cards, and the bank's questions, as a file Anki imports (File › Import, plain text):
/// question, answer, tags.
pub fn anki_tsv(dir: &Path) -> String {
    let mut out = String::from("#separator:tab\n#html:false\n#tags column:3\n");
    for item in items(dir) {
        for c in &item.cues {
            out.push_str(&format!(
                "{}\t{}\ttrek map::{} claim::{}\n",
                tsv_field(&c.question),
                tsv_field(&c.answer),
                tag(item.deck()),
                tag(&item.claim),
            ));
        }
    }
    for m in bank(dir) {
        let q = &m.question;
        let mut front = prompt_of(q);
        let options: Vec<String> = match q.get("options").or_else(|| q.get("choices")) {
            Some(serde_json::Value::Array(a)) => a
                .iter()
                .enumerate()
                .map(|(i, o)| {
                    let letter = char::from(b'A' + (i % 26) as u8);
                    format!("{letter}. {}", unlettered(&json_text(Some(o))))
                })
                .collect(),
            _ => vec![],
        };
        if !options.is_empty() {
            front = format!("{front} / {}", options.join(" / "));
        }
        let mut back = json_text(q.get("answer"));
        let explanation = json_text(q.get("explanation"));
        if !explanation.is_empty() {
            back = if back.is_empty() {
                explanation
            } else {
                format!("{back} — {explanation}")
            };
        }
        out.push_str(&format!(
            "{}\t{}\ttrek bank\n",
            tsv_field(&front),
            tsv_field(&back)
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp() -> PathBuf {
        std::env::temp_dir().join(format!("trek-study-{}", uuid::Uuid::new_v4()))
    }

    /// Noon local on a date: away from clock changes and the 04:00 day start.
    fn at(y: i32, m: u32, d: u32, h: u32) -> i64 {
        Local
            .with_ymd_and_hms(y, m, d, h, 0, 0)
            .single()
            .unwrap()
            .timestamp_millis()
    }

    fn write_map(dir: &Path, slug: &str, text: &str) {
        std::fs::create_dir_all(dir.join("map")).unwrap();
        std::fs::write(dir.join("map").join(format!("{slug}.md")), text).unwrap();
    }

    const MAP: &str = "# Transformers\n\n## Claims\n\
- **c1** Each row of X is one token's vector. [from: t1]\n\
- **c2** Attention weights in a row sum to 1. (needs c1) [from: t1, t2]\n\
- **c3** No cards for this one.\n\n\
## Links\n- c1 → c2: rows\n\n\
## Cards\n\
- **c2** Q: What do one query's weights add up to? A: 1 — softmax normalises each row.\n\
- **c2** Q: Can a weight be negative? A: No: softmax exponentiates.\n\
- **c1** Q: What is a row of X? A: One token's vector.\n\n\
## Practice\n- 2026-11-28 · c1, c2 · solved with hints (R2) · cue miss\n";

    #[test]
    fn learning_steps_go_one_then_ten_minutes_then_graduate() {
        let now = at(2026, 12, 1, 12);
        let s0 = State::default();
        let p = preview(&s0, now, 0.9);
        assert_eq!(p[0], MINUTE_MS);
        assert_eq!(p[1], 330_000);
        assert_eq!(p[2], 10 * MINUTE_MS);
        assert!(p[3] >= DAY_MS);
        assert!(p[0] < p[1] && p[1] < p[2] && p[2] < p[3]);

        let s1 = schedule(&s0, Rating::Good, now, 0.9);
        assert_eq!((s1.phase, s1.step), (Phase::Learning, 1));
        assert_eq!(s1.due_ms, now + 10 * MINUTE_MS);
        // Again goes back to the first step.
        let back = schedule(&s1, Rating::Again, now + 10 * MINUTE_MS, 0.9);
        assert_eq!((back.phase, back.step), (Phase::Learning, 0));
        assert_eq!(back.due_ms, now + 11 * MINUTE_MS);
        // Hard repeats the step.
        let hard = schedule(&s1, Rating::Hard, now + 10 * MINUTE_MS, 0.9);
        assert_eq!((hard.phase, hard.step), (Phase::Learning, 1));
        // Good on the last step graduates, a day or more out.
        let t = now + 10 * MINUTE_MS;
        let s2 = schedule(&s1, Rating::Good, t, 0.9);
        assert_eq!(s2.phase, Phase::Review);
        assert!(s2.due_ms - t >= DAY_MS);
        assert_eq!(s2.reps, 2);
        // Easy graduates further out than Good.
        let e = schedule(&s1, Rating::Easy, t, 0.9);
        assert!(e.due_ms > s2.due_ms);
        // Easy on a new claim graduates at once.
        assert_eq!(schedule(&s0, Rating::Easy, now, 0.9).phase, Phase::Review);
    }

    fn reviewed(now: i64) -> State {
        let s = schedule(&State::default(), Rating::Good, now, 0.9);
        schedule(&s, Rating::Good, now + 10 * MINUTE_MS, 0.9)
    }

    #[test]
    fn review_ratings_order_and_stability_moves_the_right_way() {
        let t0 = at(2026, 12, 1, 12);
        let s = reviewed(t0);
        let when = s.due_ms;
        let p = preview(&s, when, 0.9);
        assert!(p[0] < p[1] && p[1] < p[2] && p[2] < p[3], "{p:?}");
        assert_eq!(p[0], 10 * MINUTE_MS);

        let good = schedule(&s, Rating::Good, when, 0.9);
        assert!(good.stability > s.stability);
        assert_eq!(good.phase, Phase::Review);
        let again = schedule(&s, Rating::Again, when, 0.9);
        assert!(again.stability < s.stability);
        assert_eq!((again.phase, again.lapses), (Phase::Relearning, 1));
        assert!(again.difficulty > s.difficulty);
        assert!(schedule(&s, Rating::Easy, when, 0.9).difficulty < s.difficulty);
        // Relearning: Good graduates again.
        let back = schedule(&again, Rating::Good, when + 10 * MINUTE_MS, 0.9);
        assert_eq!(back.phase, Phase::Review);
        assert!(back.due_ms >= when + 10 * MINUTE_MS + DAY_MS);

        // Higher retention, shorter intervals.
        assert!(preview(&s, when, 0.95)[2] < preview(&s, when, 0.8)[2]);
        // Deterministic.
        assert_eq!(schedule(&s, Rating::Good, when, 0.9), good);
    }

    #[test]
    fn retrievability_follows_the_curve() {
        let t0 = at(2026, 12, 1, 12);
        assert_eq!(retrievability(&State::default(), t0), 0.0);
        let s = reviewed(t0);
        assert!((retrievability(&s, s.last_ms) - 1.0).abs() < 1e-9);
        // At t = S, R = 0.9 by construction.
        let at_s = s.last_ms + (s.stability * DAY_MS as f64) as i64;
        assert!((retrievability(&s, at_s) - 0.9).abs() < 1e-3);
        assert!(retrievability(&s, at_s + DAY_MS) < 0.9);
    }

    #[test]
    fn labels() {
        assert_eq!(interval_label(MINUTE_MS), "1m");
        assert_eq!(interval_label(330_000), "6m");
        assert_eq!(interval_label(10 * MINUTE_MS), "10m");
        assert_eq!(interval_label(5 * 3_600_000), "5h");
        assert_eq!(interval_label(3 * DAY_MS), "3d");
        assert_eq!(interval_label(61 * DAY_MS), "2mo");
        assert_eq!(interval_label(438 * DAY_MS), "1.2y");
        assert_eq!(interval_label(365 * DAY_MS), "1y");
        assert_eq!(Rating::from_key(3), Some(Rating::Good));
        assert_eq!(Rating::from_key(5), None);
    }

    #[test]
    fn items_come_from_cards_in_claim_order() {
        let dir = temp();
        write_map(&dir, "transformers", MAP);
        let all = items(&dir);
        assert_eq!(
            all.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(),
            ["transformers#c1", "transformers#c2"]
        );
        assert_eq!(all[1].claim_text, "Attention weights in a row sum to 1.");
        assert_eq!(all[1].cues.len(), 2);
        assert_eq!(all[1].cues[1].answer, "No: softmax exponentiates.");
        assert_eq!(all[0].map_title, "Transformers");
        let m = memory(&dir, at(2026, 12, 1, 12));
        assert_eq!(m.len(), 2);
        assert!(m.values().all(|m| *m == Memory::New));
        let _ = std::fs::remove_dir_all(dir);
    }

    fn deck_map(n: usize) -> String {
        let mut t = String::from("# Deck\n\n## Cards\n");
        for i in 0..n {
            t.push_str(&format!("- **c{i}** Q: q{i} A: a{i}\n"));
        }
        t
    }

    #[test]
    fn queue_orders_learning_then_due_then_new_within_the_daily_allowance() {
        let dir = temp();
        write_map(&dir, "a", &deck_map(5));
        write_map(&dir, "b", &deck_map(2));
        set_new_per_day(&dir, 3).unwrap();
        let day1 = at(2026, 12, 1, 12);
        let (q, c) = queue(&dir, day1, None);
        // Three new from a (its allowance), both from b.
        assert_eq!(
            c,
            Counts {
                learning: 0,
                due: 0,
                new: 5,
                missed: 0
            }
        );
        assert_eq!(
            q.iter().map(|n| n.item.id.as_str()).collect::<Vec<_>>(),
            ["a#c0", "a#c1", "a#c2", "b#c0", "b#c1"]
        );
        assert!(q.iter().all(|n| n.is_new));
        // One deck only.
        assert_eq!(queue(&dir, day1, Some("b")).1.new, 2);

        // Start two of a: each counts against a's allowance.
        rate(&dir, "a#c0", 0, Rating::Good, day1).unwrap();
        rate(&dir, "a#c1", 0, Rating::Easy, day1).unwrap();
        let (q, c) = queue(&dir, day1 + 1000, Some("a"));
        assert_eq!((c.learning, c.new), (0, 1));
        assert_eq!(q[0].item.id, "a#c2");
        // a#c0's learning step comes up once ready, first.
        let (q, c) = queue(&dir, day1 + 10 * MINUTE_MS, Some("a"));
        assert_eq!(c.learning, 1);
        assert_eq!(q[0].item.id, "a#c0");
        assert!(!q[0].is_new);

        // Graduate a#c0; the next study day the allowance is back, and due reviews come before new.
        rate(&dir, "a#c0", 0, Rating::Good, day1 + 10 * MINUTE_MS).unwrap();
        let later = day1 + 30 * DAY_MS;
        let (q, c) = queue(&dir, later, Some("a"));
        assert_eq!(c.due, 2);
        assert_eq!(c.new, 3);
        // Lowest retrievability first: a#c0 (Good, shorter stability) before a#c1 (Easy).
        assert_eq!(q[0].item.id, "a#c0");
        assert_eq!(q[1].item.id, "a#c1");
        assert!(q[2].is_new);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn cue_draw_is_weighted_and_learning_keeps_its_cue() {
        // Again (4) against Easy (1): about four in five.
        let picks = (0..10_000u64)
            .filter(|i| pick(&[4, 1], seed(&[&i.to_string()])) == 0)
            .count();
        assert!((7_600..8_400).contains(&picks), "{picks}");
        assert_eq!(pick(&[0, 0, 5], 7), 2);
        assert_eq!(seed(&["a", "b"]), seed(&["a", "b"]));
        assert_ne!(seed(&["ab", ""]), seed(&["a", "b"]));

        let dir = temp();
        write_map(&dir, "t", MAP);
        let now = at(2026, 12, 1, 12);
        let first = queue(&dir, now, None).0;
        let c2 = first.iter().find(|n| n.item.id == "t#c2").unwrap();
        // The same inputs draw the same cue.
        assert_eq!(
            queue(&dir, now, None)
                .0
                .iter()
                .find(|n| n.item.id == "t#c2")
                .unwrap()
                .cue,
            c2.cue
        );
        // Shown cue 1 and rated Again: it stays on cue 1 through learning, whatever the draw says.
        rate(&dir, "t#c2", 1, Rating::Again, now).unwrap();
        for step in 1..20 {
            let t = now + step * MINUTE_MS + DAY_MS / 100;
            let next = queue(&dir, t, None)
                .0
                .into_iter()
                .find(|n| n.item.id == "t#c2")
                .unwrap();
            assert_eq!(next.cue, 1);
            rate(&dir, "t#c2", 1, Rating::Again, t).unwrap();
        }
        let store = Store::load(&dir);
        assert_eq!(store.cue_last.get("t#c2/1"), Some(&1));
        assert_eq!(store.log.len(), 20);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn bank_follows_sm2() {
        let dir = temp();
        let now = at(2026, 12, 1, 12);
        let q = serde_json::json!({"prompt": "2 + 2?", "options": ["3", "4"], "answer": "B"});
        record_miss(&dir, "thread-1", "Arithmetic", q.clone(), now).unwrap();
        assert!(bank_due(&dir, now).is_empty());
        let due = bank_due(&dir, now + RETRY_MS);
        assert_eq!(due.len(), 1);
        let id = due[0].id.clone();
        assert_eq!(id, missed_id(&q));
        assert_eq!(id.len(), 12);
        assert_eq!(due[0].ease, 2.5);

        // Wrong: 10 minutes, ease down.
        let t1 = now + RETRY_MS;
        retry(&dir, &id, false, t1).unwrap();
        let m = &bank(&dir)[0];
        assert_eq!(m.due_ms, t1 + RETRY_MS);
        assert!((m.ease - 2.3).abs() < 1e-9);
        // Right after a miss: 3 days.
        let t2 = t1 + RETRY_MS;
        retry(&dir, &id, true, t2).unwrap();
        let m = &bank(&dir)[0];
        assert_eq!(m.interval_days, 3.0);
        assert_eq!(m.due_ms, t2 + 3 * DAY_MS);
        assert!((m.ease - 2.35).abs() < 1e-9);
        // Right again: interval × ease.
        let t3 = m.due_ms;
        retry(&dir, &id, true, t3).unwrap();
        let m = &bank(&dir)[0];
        assert!((m.interval_days - 3.0 * 2.35).abs() < 1e-9);
        assert_eq!(m.tries.len(), 3);

        // Missed again: due in 10 minutes, tries kept.
        record_miss(&dir, "thread-2", "Arithmetic", q.clone(), t3 + DAY_MS).unwrap();
        let all = bank(&dir);
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].due_ms, t3 + DAY_MS + RETRY_MS);
        assert_eq!(all[0].tries.len(), 3);

        // Ease bounds.
        let mut m = all[0].clone();
        for _ in 0..20 {
            retry_missed(&mut m, false, t3);
        }
        assert!((m.ease - 1.3).abs() < 1e-9);
        for _ in 0..80 {
            retry_missed(&mut m, true, t3);
        }
        assert!((m.ease - 3.0).abs() < 1e-9);
        assert_eq!(m.interval_days, 365.0);
        assert!(retry(&dir, "nope", true, t3).is_err());

        // Counted in the queue.
        assert_eq!(queue(&dir, t3 + DAY_MS + RETRY_MS, None).1.missed, 1);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn anki_export_escapes_fields() {
        let dir = temp();
        write_map(
            &dir,
            "t",
            "# T\n\n## Cards\n- **c1** Q: Tab\there? A: Yes\tand  spaced\n",
        );
        let q = serde_json::json!({
            "prompt": "Pick one\nplease",
            "options": ["B. already lettered", "plain"],
            "answer": "A",
            "explanation": "Because\tso."
        });
        record_miss(&dir, "th", "T", q, at(2026, 12, 1, 12)).unwrap();
        let tsv = anki_tsv(&dir);
        let lines: Vec<&str> = tsv.lines().collect();
        assert_eq!(
            &lines[..3],
            ["#separator:tab", "#html:false", "#tags column:3"]
        );
        assert_eq!(lines[3], "Tab here?\tYes and spaced\ttrek map::t claim::c1");
        assert_eq!(
            lines[4],
            "Pick one please / A. already lettered / B. plain\tA — Because so.\ttrek bank"
        );
        assert!(lines.iter().all(|l| l.matches('\t').count() <= 2));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn store_round_trips_and_settings_stick() {
        let dir = temp();
        assert_eq!(Store::load(&dir), Store::default());
        set_retention(&dir, 1.5).unwrap();
        set_new_per_day(&dir, 7).unwrap();
        let s = Store::load(&dir);
        assert_eq!((s.retention, s.new_per_day), (0.99, 7));
        assert!(!dir.join("review.json.tmp").exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Damaged records of the learner's are still there after the next change to them.
    #[test]
    fn a_damaged_record_is_kept_through_the_next_save() {
        let dir = temp();
        std::fs::create_dir_all(&dir).unwrap();
        let kept = |file: &str| std::fs::read_to_string(dir.join(file)).unwrap();
        let odd = r#"{"new_per_day": 7, "states": 5}"#;
        std::fs::write(store_file(&dir), odd).unwrap();
        set_retention(&dir, 0.8).unwrap();
        let s = Store::load(&dir);
        assert_eq!((s.retention, s.new_per_day), (0.8, 7));
        assert_eq!(kept("review.unread.json"), odd);
        std::fs::write(bank_file(&dir), "[{\"id\":").unwrap();
        record_miss(&dir, "t", "x", serde_json::json!({"prompt": "?"}), 1).unwrap();
        assert_eq!(load_bank(&dir).len(), 1);
        assert_eq!(kept("bank.unread.json"), "[{\"id\":");
        let tasks = b"# Tasks\n\n## To do\n\n- [ ] caf\xe9\n";
        std::fs::write(dir.join("tasks.md"), tasks).unwrap();
        assert_eq!(super::super::tasks::board(&dir).len(), 1);
        assert_eq!(std::fs::read(dir.join("tasks.unread.md")).unwrap(), tasks);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn study_days_start_at_four() {
        let late = Local
            .with_ymd_and_hms(2026, 12, 2, 1, 30, 0)
            .single()
            .unwrap()
            .timestamp_millis();
        assert_eq!(study_day(late), "2026-12-01");
        assert_eq!(study_day(at(2026, 12, 2, 12)), "2026-12-02");
        let start = day_start_ms(NaiveDate::from_ymd_opt(2026, 12, 2).unwrap());
        assert_eq!(study_day(start), "2026-12-02");
        assert_eq!(study_day(start - 1), "2026-12-01");
        assert_eq!(day_end_ms(at(2026, 12, 1, 12)), start);
    }
}
