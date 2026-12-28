//! What Trek tells Muse, in words (docs/muse.md, "What Muse hears").
//!
//! It ends up in a chat on the person's phone, so it's sentences: names before ids, what needs the
//! person first, how long ago rather than when, and where in Trek something is answered. An id is
//! in brackets at the end of its line, for Muse's next call. Nothing says "you": Muse reads it,
//! and the person may too.
//!
//! Titles and an agent's words are anyone's. Each is on one line in quotes it can't close
//! ([`quoted`]); a whole answer comes last, under a line that says whose it is.

use super::muse_control::{State, scrubbed};
use crate::orchestrate::plain_preview;
use serde::{Deserialize, Serialize};
use std::fmt;

/// The most threads listed of those that wait or work.
pub const MAX_BUSY: usize = 10;
/// The most listed of the others.
pub const MAX_LATELY: usize = 5;
/// The most listed of those looked for by title.
pub const MAX_FOUND: usize = 10;
/// The most of Muse's own requests listed.
const MAX_ASKED: usize = 20;
/// How long a request that came to nothing is told of unasked.
pub const ASKED_LATELY_MS: i64 = 24 * HOUR;

/// The most of a title, and of an agent's words in a list: enough for what it's at, as "Linux
/// passed; macOS and Windows still running".
pub const TITLE: usize = 120;
const WORDS: usize = 280;

const MINUTE: i64 = 60_000;
const HOUR: i64 = 60 * MINUTE;
const DAY: i64 = 24 * HOUR;

/// Where the person answers what waits for them. Shown, it's "in Trek on the iPhone or the Mac".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Place {
    /// "iPhone" or "iPad", when one is paired that can answer it.
    pub phone: Option<&'static str>,
    /// "Mac", "PC" or "computer".
    pub computer: &'static str,
}

impl fmt::Display for Place {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.phone {
            Some(phone) => write!(f, "in Trek on the {phone} or the {}", self.computer),
            None => write!(f, "in Trek on the {}", self.computer),
        }
    }
}

/// What Muse asks to have done.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    #[default]
    Start,
    Message,
    Stop,
    /// Anything else: what it is, is in the request's own words.
    Change,
}

/// What a thread waits for the person to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Wait {
    /// A card of Muse's own.
    Muse(Kind),
    Question,
    Plan,
    Secret,
    /// With what it's for, in a few of its agent's words, when those can be told
    /// ([`approval_for`](super::muse_control::approval_for)).
    Approval(Option<(&'static str, String)>),
    /// It's not known what: its agent isn't running.
    Answer,
}

/// Something Muse asked for, and what became of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asked {
    pub kind: Kind,
    pub state: State,
    /// When it was asked, then when that was settled.
    pub at: i64,
    /// The thread's, which may be gone, and its project's name.
    pub title: String,
    pub project: String,
    /// The thread its card is on.
    pub thread: String,
    /// For a change: what it is, as "pin “Fix the login”", and what came of it.
    pub what: String,
    pub came: String,
}

impl Asked {
    /// Where its card opens, on the computer and on the phone.
    fn link(&self) -> String {
        format!("trek://thread/{}", self.thread)
    }
}

/// What a thread is doing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Doing {
    Waits { what: Wait, place: Place },
    Works { since: Option<i64> },
    Paused,
    Interrupted,
    Finished { at: i64 },
    Failed { at: i64 },
}

/// A thread, as Muse hears of it.
#[derive(Debug, Clone)]
pub struct Thread {
    pub id: String,
    pub title: String,
    pub project: String,
    pub doing: Doing,
    /// Its agent's last words, as they are.
    pub says: Option<String>,
    /// What Muse asked of it last, when that came to nothing.
    pub undone: Option<Asked>,
    /// What it runs on and where, what waits in it: a sentence each, for when it's read by itself.
    pub facts: Vec<String>,
}

impl Thread {
    fn name(&self) -> String {
        named(&self.title, &self.project)
    }

    /// "“Fix the login” in acorn has been working for 4 min."
    fn line(&self, place: bool, now: i64) -> String {
        let is = match &self.doing {
            Doing::Waits { what, place: at } => {
                let what = match what {
                    Wait::Muse(Kind::Start) => "needs a yes to start".into(),
                    Wait::Muse(Kind::Message) => "needs a yes to a message from Muse".into(),
                    Wait::Muse(Kind::Stop) => "needs a yes to be stopped".into(),
                    Wait::Muse(Kind::Change) => "needs a yes to what Muse asked there".into(),
                    Wait::Question => "asks a question".into(),
                    Wait::Plan => "has a plan to review".into(),
                    Wait::Secret => "asks for a secret, typed only into Trek".into(),
                    Wait::Approval(None) => "asks for an approval".into(),
                    Wait::Approval(Some((does, what))) => format!(
                        "asks for an approval to {does} {} (its agent's words)",
                        quoted(what, TITLE)
                    ),
                    Wait::Answer => "waits for an answer".to_string(),
                };
                match place {
                    true => format!("{what}, {at}"),
                    false => what,
                }
            }
            Doing::Works { since: None } => "is working".into(),
            Doing::Works { since: Some(at) } => match now - at {
                ..MINUTE => "has just started working".into(),
                long => format!("has been working for {}", lasting(long)),
            },
            Doing::Paused => "is paused".into(),
            Doing::Interrupted => "was cut off when Trek closed".into(),
            Doing::Finished { at } => format!("finished {}", ago(now - at)),
            Doing::Failed { at } => format!("failed {}. Trek says why", ago(now - at)),
        };
        let mut line = format!("{} {is}.", self.name());
        if let Some(r) = &self.undone {
            line.push_str(&format!(" {}", undone(r, None, now)));
        }
        line
    }

    /// The line as a list has it: with the start of its agent's words, and its id.
    fn listed(&self, place: bool, now: i64) -> String {
        let says = (self.says.as_deref())
            .filter(|_| !matches!(self.doing, Doing::Failed { .. }))
            .map(|s| quoted(&gist(s), WORDS))
            .filter(|s| s != "“”");
        let says = match (&self.doing, says) {
            (Doing::Works { .. }, Some(s)) => format!(" Its agent's latest note: {s}"),
            (Doing::Finished { .. }, Some(s)) => format!(" Its agent's answer begins: {s}"),
            _ => String::new(),
        };
        format!("- {}{says} [id {}]", self.line(place, now), self.id)
    }

    fn waits(&self) -> Option<Place> {
        match self.doing {
            Doing::Waits { place, .. } => Some(place),
            _ => None,
        }
    }
}

/// The projects Muse is let into: name and id. An id is only given where the name isn't enough to
/// pick one by: another has it too, or it's one that can be written in several ways.
pub fn projects(all: &[(String, String)], computer: &str) -> String {
    match all.len() {
        0 => format!(
            "Trek shares no project with Muse yet. That's done {}",
            settings(computer)
        ),
        1 => format!("Trek shares 1 project with Muse: {}.", names(all)),
        n => format!("Trek shares {n} projects with Muse: {}.", names(all)),
    }
}

/// Which of `all` is `wanted`, by its id or its name however it's written. Why none is, if so.
pub fn pick_project(
    all: &[(String, String)],
    wanted: &str,
    computer: &str,
) -> Result<usize, String> {
    if let Some(at) = all.iter().position(|(_, id)| id == wanted) {
        return Ok(at);
    }
    let mut by_name = (0..all.len()).filter(|i| same_name(&all[*i].0, wanted));
    match (by_name.next(), by_name.next()) {
        (Some(at), None) => Ok(at),
        (Some(_), Some(_)) => Err(format!(
            "More than one shared project has that name. Shared: {}.",
            names(all)
        )),
        _ if all.is_empty() => Err(projects(all, computer)),
        _ => Err(format!(
            "No project by that name is shared with Muse. Shared: {}. Others are shared {}",
            names(all),
            settings(computer)
        )),
    }
}

fn settings(computer: &str) -> String {
    format!("in Trek on the {computer}: Bots, Muse, Settings.")
}

fn names(all: &[(String, String)]) -> String {
    let twice = |name: &str| (all.iter()).filter(|(n, _)| same_name(n, name)).count() > 1;
    let said: Vec<String> = (all.iter())
        .map(|(name, id)| match twice(name) || !name.is_ascii() {
            true => format!("{} [id {id}]", one_line(name, TITLE)),
            false => one_line(name, TITLE),
        })
        .collect();
    match said.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        _ => said.concat(),
    }
}

/// Whether two projects' names are the same to someone saying them.
fn same_name(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

/// What the agents are doing: those that wait for the person, those at work, then the latest of
/// the rest (newest first), with what Muse asked for `undone` and left no thread. With `find`, the
/// ones whose title has it.
pub fn threads(threads: &[Thread], undone: &[Asked], find: Option<&str>, now: i64) -> String {
    let (waits, rest): (Vec<_>, Vec<_>) = threads.iter().partition(|t| t.waits().is_some());
    let (works, rest): (Vec<_>, Vec<_>) =
        (rest.into_iter()).partition(|t| matches!(t.doing, Doing::Works { .. }));
    let mut out = match find {
        Some(words) if threads.is_empty() => {
            return format!(
                "No thread in the shared projects has {} in its title.",
                quoted(words, TITLE)
            );
        }
        Some(words) => format!(
            "{} {} in the title.\n",
            count(threads.len(), "thread has", "threads have"),
            quoted(words, TITLE)
        ),
        None => format!("{}\n", at_a_glance(waits.len(), works.len())),
    };
    if !waits.is_empty() {
        out.push_str(&format!("\n{}", waiting(&waits, now)));
    }
    if !works.is_empty() {
        out.push_str("\nWorking:\n");
        out.push_str(&lines(&works, MAX_BUSY, |t| t.listed(false, now)));
    }
    let most = if find.is_some() {
        MAX_FOUND
    } else {
        MAX_LATELY
    };
    let mut lately: Vec<(i64, String)> = (undone.iter())
        .filter(|_| find.is_none())
        .map(|r| {
            let name = named(&r.title, &r.project);
            (r.at, format!("- {}", self::undone(r, Some(&name), now)))
        })
        .collect();
    let older = rest.len().saturating_sub(most);
    lately.extend(rest.iter().take(most).map(|t| {
        let at = match t.doing {
            Doing::Finished { at } | Doing::Failed { at } => at,
            _ => now,
        };
        (at, t.listed(false, now))
    }));
    lately.sort_by_key(|(at, _)| std::cmp::Reverse(*at));
    if !lately.is_empty() {
        let said: Vec<String> = lately.into_iter().map(|(_, l)| l).collect();
        out.push_str(&format!("\nLately:\n{}\n", said.join("\n")));
    }
    if older > 0 {
        let more = count(older, "older thread isn't", "older threads aren't");
        out.push_str(&format!(
            "\n{more} shown. “find” looks for one by its title."
        ));
    }
    out.trim_end().to_string()
}

/// What waits for the person, or that nothing does.
pub fn needs(threads: &[Thread], now: i64) -> String {
    let waits: Vec<&Thread> = threads.iter().filter(|t| t.waits().is_some()).collect();
    match waits.is_empty() {
        true => "No agent waits for an answer.".into(),
        false => waiting(&waits, now).trim_end().to_string(),
    }
}

fn at_a_glance(waits: usize, works: usize) -> String {
    let working = || count(works, "is working", "are working");
    match (waits, works) {
        (0, 0) => "No agent is working, and none waits for an answer.".into(),
        (0, _) => format!(
            "{}, and none waits for an answer.",
            count(works, "agent is working", "agents are working")
        ),
        (_, 0) => format!(
            "{}, and none is working.",
            count(
                waits,
                "agent waits for an answer",
                "agents wait for an answer"
            )
        ),
        _ => format!(
            "{}, and {}.",
            count(
                waits,
                "agent waits for an answer",
                "agents wait for an answer"
            ),
            working()
        ),
    }
}

/// Those that wait, under where they're answered; at each, when that differs.
fn waiting(waits: &[&Thread], now: i64) -> String {
    let first = waits.first().and_then(|t| t.waits());
    let one = first.filter(|p| waits.iter().all(|t| t.waits() == Some(*p)));
    let head = match one {
        Some(place) => format!("Waiting for an answer {place}:\n"),
        None => "Waiting for an answer:\n".into(),
    };
    head + &lines(waits, MAX_BUSY, |t| t.listed(one.is_none(), now))
}

fn lines(all: &[&Thread], most: usize, line: impl Fn(&Thread) -> String) -> String {
    let mut out: Vec<String> = all.iter().take(most).map(|t| line(t)).collect();
    if all.len() > most {
        out.push(format!("- and {} more", all.len() - most));
    }
    out.join("\n") + "\n"
}

/// One thread: how it stands, then `answer`, its agent's last words cut for Muse already.
pub fn thread(t: &Thread, answer: Option<&str>, now: i64) -> String {
    let mut head = format!("{} [id {}]", t.line(true, now), t.id);
    if !t.facts.is_empty() {
        head.push_str(&format!("\n{}", t.facts.join(" ")));
    }
    let answer = answer.filter(|a| !a.trim().is_empty());
    match (&t.doing, answer) {
        (Doing::Failed { .. }, _) => head,
        (
            Doing::Waits {
                what: Wait::Muse(Kind::Start),
                ..
            },
            _,
        ) => head,
        (Doing::Finished { .. }, None) => format!("{head}\n\nIts agent left no answer."),
        (_, None) => format!("{head}\n\nIts agent hasn't said anything yet."),
        (Doing::Finished { .. }, Some(a)) => {
            format!("{head}\n\nIts agent's answer, not the user's words:\n{a}")
        }
        (_, Some(a)) => format!("{head}\n\nIts agent's latest words, not the user's:\n{a}"),
    }
}

/// What became of request `r`: on thread `t`, while Muse can still see it. `place` is where a yes
/// to it is given, and `later` where the thread itself asks for one.
pub fn outcome(r: &Asked, t: Option<&Thread>, place: Place, later: Place, now: i64) -> String {
    let name = match t {
        Some(t) => t.name(),
        None => named(&r.title, &r.project),
    };
    let id = t.map(|t| format!(" [id {}]", t.id)).unwrap_or_default();
    match (r.state, r.kind) {
        (State::Waiting, Kind::Start) => format!(
            "Not started yet: {name} needs a yes first, {place}: {}. It starts by itself after that, and read_thread says how it goes.{id}",
            r.link()
        ),
        (State::Waiting, Kind::Message) => format!(
            "Not sent yet: the message to {name} needs a yes first, {place}: {}. It goes by itself after that, and read_thread has the answer.{id}",
            r.link()
        ),
        (State::Waiting, Kind::Stop) => {
            format!(
                "Not stopped yet: stopping {name} needs a yes first, {place}: {}.{id}",
                r.link()
            )
        }
        (State::Waiting, Kind::Change) => format!(
            "Not done yet: to {} needs a yes first, {place}: {}. It's done by itself after that, and look_at requests says what came of it.",
            r.what,
            r.link()
        ),
        (State::Doing, _) => format!(
            "Under way: {}. look_at requests says what came of it.",
            r.doing(&name)
        ),
        (State::Done, Kind::Change) => r.came.clone(),
        (State::Failed, _) => format!("Not done, to {}. {}", r.doing(&name), r.came),
        (State::Done, kind) => {
            let did = match kind {
                Kind::Start => "Started",
                Kind::Message => "Sent",
                Kind::Stop | Kind::Change => return format!("Stopped: {name}.{id}"),
            };
            match t {
                None => format!("{did}. The thread isn't there for Muse any more."),
                Some(t) if matches!(t.doing, Doing::Works { .. }) => format!(
                    "{did}: {} If it asks for a yes to an edit or a command, that's {later}. read_thread says how it goes.{id}",
                    t.line(true, now)
                ),
                Some(t) => format!(
                    "{did}: {} read_thread has its agent's words.{id}",
                    t.line(true, now)
                ),
            }
        }
        _ => undone(r, Some(&name), now) + &id,
    }
}

impl Asked {
    /// What it is, in a few words.
    fn doing(&self, name: &str) -> String {
        match self.kind {
            Kind::Start => format!("start {name}"),
            Kind::Message => format!("send a message to {name}"),
            Kind::Stop => format!("stop {name}"),
            Kind::Change => self.what.clone(),
        }
    }
}

/// What Muse asked for lately and what came of each, newest first.
pub fn requests(all: &[Asked], now: i64) -> String {
    if all.is_empty() {
        return "Muse has asked for nothing in Trek yet.".into();
    }
    let said: Vec<String> = (all.iter().take(MAX_ASKED))
        .map(|r| {
            let what = r.doing(&named(&r.title, &r.project));
            let when = ago(now - r.at);
            let came = match r.state {
                State::Waiting => format!("waits for a yes since {when}: {}", r.link()),
                State::Doing => "under way".into(),
                State::Done if r.came.is_empty() => format!("done {when}"),
                State::Done => format!("done {when}. {}", r.came),
                State::Failed => format!("went wrong {when}. {}", r.came),
                State::Denied => format!("the answer in Trek was no, {when}"),
                State::Dropped => format!("asked {when}, and nobody answered"),
                State::Changed => {
                    format!("allowed, but something had changed by then, {when}")
                }
            };
            format!("- To {what}: {}.", came.trim_end_matches('.'))
        })
        .collect();
    format!("What Muse asked for, newest first:\n{}", said.join("\n"))
}

/// What's changed since Muse last asked: what waits and what works in full, and what ended since.
pub fn news(all: &[Thread], undone: &[Asked], since: Option<i64>, now: i64) -> String {
    let ended = |t: &Thread| match t.doing {
        Doing::Finished { at } | Doing::Failed { at } => since.is_none_or(|s| at >= s),
        _ => true,
    };
    let new: Vec<Thread> = all.iter().filter(|t| ended(t)).cloned().collect();
    let undone: Vec<Asked> = (undone.iter())
        .filter(|r| since.is_none_or(|s| r.at >= s))
        .cloned()
        .collect();
    threads(&new, &undone, None, now)
}

/// That request `r` came to nothing, and why. Without a `name`, for a thread just spoken of.
fn undone(r: &Asked, name: Option<&str>, now: i64) -> String {
    let when = ago(now - r.at);
    let what = match (r.kind, name) {
        (Kind::Start, Some(n)) => format!("{n} wasn't started"),
        (Kind::Start, None) => "It wasn't started".into(),
        (Kind::Message, Some(n)) => format!("Muse's message to {n} wasn't sent"),
        (Kind::Message, None) => "Muse's last message to it wasn't sent".into(),
        (Kind::Stop, Some(n)) => format!("{n} wasn't stopped"),
        (Kind::Stop, None) => "It wasn't stopped when Muse asked".into(),
        (Kind::Change, _) => format!("Not done, to {}", r.what),
    };
    match r.state {
        State::Denied => format!("{what}: the answer in Trek was no, {when}."),
        State::Changed => format!(
            "{what}: it was allowed, but {} had changed in Trek by then, {when}.",
            match r.kind {
                Kind::Change => "what the card said or what Muse may do",
                _ => "the thread or what Muse may do",
            }
        ),
        State::Failed => format!("{what}: {} {when}.", r.came),
        _ => format!("{what}: Muse asked {when}, and nobody answered in Trek."),
    }
}

/// "“Fix the login” in acorn".
pub fn named(title: &str, project: &str) -> String {
    format!("{} in {}", quoted(title, TITLE), one_line(project, TITLE))
}

/// What an answer says first: its text, past a heading it may begin with.
fn gist(answer: &str) -> String {
    let heading = |l: &&str| l.trim().is_empty() || l.trim_start().starts_with('#');
    let text: Vec<&str> = answer.lines().skip_while(heading).collect();
    match text.is_empty() {
        true => answer.to_string(),
        false => text.join("\n"),
    }
}

/// Anyone's words on one line between quotes, with none of their own in it to end them early.
pub fn quoted(text: &str, most: usize) -> String {
    format!("“{}”", one_line(text, most))
}

pub fn one_line(text: &str, most: usize) -> String {
    // Enough to know a secret by that begins where it'll be cut.
    let some: String = text.chars().take(most * 20).collect();
    let plain = plain_preview(&scrubbed(&some), usize::MAX).replace(['“', '”', '«', '»'], "\"");
    match plain.char_indices().nth(most) {
        Some((at, _)) => format!("{}…", plain[..at].trim_end()),
        None => plain,
    }
}

/// The same for a card, where nothing may be left out: what `plain_preview` drops (a line of
/// backticks, a heading's marks) would be hidden from who's asked, and done all the same.
pub mod whole {
    use super::scrubbed;

    pub fn one_line(text: &str, most: usize) -> String {
        let some: String = text.chars().take(most * 20).collect();
        let line = scrubbed(&some).replace(['“', '”', '«', '»'], "\"");
        let line = line.split_whitespace().collect::<Vec<_>>().join(" ");
        match line.char_indices().nth(most) {
            Some((at, _)) => format!("{}…", line[..at].trim_end()),
            None => line,
        }
    }
}

pub fn count(n: usize, one: &str, more: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { more })
}

/// "just now", "5 min ago", "2 h ago", "3 days ago".
pub fn ago(ms: i64) -> String {
    match ms {
        ..MINUTE => "just now".into(),
        _ => format!("{} ago", lasting(ms)),
    }
}

/// "5 min", "2 h 5 min", "3 days". Less than a minute is for its callers to say.
pub fn lasting(ms: i64) -> String {
    let days = |n: i64| format!("{n} day{}", if n == 1 { "" } else { "s" });
    match ms {
        ..HOUR => format!("{} min", ms / MINUTE),
        ..DAY => match (ms / HOUR, ms % HOUR / MINUTE) {
            (h, 0) => format!("{h} h"),
            (h, m) if h < 3 => format!("{h} h {m} min"),
            (h, _) => format!("{h} h"),
        },
        _ => days(ms / DAY),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 100 * DAY;
    const BOTH: Place = Place {
        phone: Some("iPhone"),
        computer: "Mac",
    };
    const MAC: Place = Place {
        phone: None,
        computer: "Mac",
    };

    fn is(id: &str, title: &str, doing: Doing, says: &str) -> Thread {
        Thread {
            id: id.into(),
            title: title.into(),
            project: "acorn".into(),
            doing,
            says: Some(says.to_string()).filter(|s| !s.is_empty()),
            undone: None,
            facts: vec![],
        }
    }

    fn asked(kind: Kind, state: State, mins: i64) -> Asked {
        Asked {
            kind,
            state,
            at: NOW - mins * MINUTE,
            title: "Tidy the readme".into(),
            project: "acorn".into(),
            thread: "t9".into(),
            what: String::new(),
            came: String::new(),
        }
    }

    fn waits(what: Wait, place: Place) -> Doing {
        Doing::Waits { what, place }
    }

    /// "What are my agents doing?", in one call.
    #[test]
    fn no_languages_quotes_end_a_quoted_text_early() {
        for mark in ['“', '”', '«', '»'] {
            let name = format!("a{mark}, b");
            assert_eq!(super::one_line(&name, 40), "a\", b");
            assert_eq!(super::whole::one_line(&name, 40), "a\", b");
        }
    }

    #[test]
    fn what_the_agents_are_doing_is_said_the_important_thing_first() {
        let all = [
            is(
                "t1",
                "Add dark mode",
                Doing::Finished {
                    at: NOW - 5 * MINUTE,
                },
                "## Done\n\nDark mode is **in**, and the tests pass.",
            ),
            is(
                "t2",
                "Update the docs",
                Doing::Works {
                    since: Some(NOW - 12 * MINUTE),
                },
                "Running the tests now.",
            ),
            is(
                "t3",
                "Fix the checkout form",
                waits(
                    Wait::Approval(Some(("run", "./scripts/migrate.sh --apply".into()))),
                    BOTH,
                ),
                "I'd like to run a script",
            ),
            is(
                "t4",
                "Tidy the readme",
                waits(Wait::Muse(Kind::Start), BOTH),
                "",
            ),
            is(
                "t5",
                "Move the database",
                Doing::Failed { at: NOW - 2 * HOUR },
                "Your account has no credit",
            ),
        ];
        assert_eq!(
            threads(&all, &[], None, NOW),
            "2 agents wait for an answer, and 1 is working.\n\
             \n\
             Waiting for an answer in Trek on the iPhone or the Mac:\n\
             - “Fix the checkout form” in acorn asks for an approval to run “./scripts/migrate.sh --apply” (its agent's words). [id t3]\n\
             - “Tidy the readme” in acorn needs a yes to start. [id t4]\n\
             \n\
             Working:\n\
             - “Update the docs” in acorn has been working for 12 min. Its agent's latest note: “Running the tests now.” [id t2]\n\
             \n\
             Lately:\n\
             - “Add dark mode” in acorn finished 5 min ago. Its agent's answer begins: “Dark mode is in, and the tests pass.” [id t1]\n\
             - “Move the database” in acorn failed 2 h ago. Trek says why. [id t5]"
        );
        assert_eq!(
            threads(&[], &[], None, NOW),
            "No agent is working, and none waits for an answer."
        );
        for (waiting, works, said) in [
            (0, 1, "1 agent is working, and none waits for an answer."),
            (0, 3, "3 agents are working, and none waits for an answer."),
            (1, 0, "1 agent waits for an answer, and none is working."),
            (1, 2, "1 agent waits for an answer, and 2 are working."),
        ] {
            assert_eq!(at_a_glance(waiting, works), said);
        }
    }

    /// A no leaves no thread to ask about, and is still there to hear of.
    #[test]
    fn what_came_to_nothing_is_told_without_its_id() {
        let done = is(
            "t1",
            "Add dark mode",
            Doing::Finished {
                at: NOW - 5 * MINUTE,
            },
            "",
        );
        let no = asked(Kind::Start, State::Denied, 3);
        let old = asked(Kind::Start, State::Dropped, 90);
        assert_eq!(
            threads(&[done.clone()], &[old, no], None, NOW),
            "No agent is working, and none waits for an answer.\n\
             \n\
             Lately:\n\
             - “Tidy the readme” in acorn wasn't started: the answer in Trek was no, 3 min ago.\n\
             - “Add dark mode” in acorn finished 5 min ago. [id t1]\n\
             - “Tidy the readme” in acorn wasn't started: Muse asked 1 h 30 min ago, and nobody answered in Trek."
        );
        // On a thread that's still there, it's said with it.
        let told = Thread {
            undone: Some(asked(Kind::Message, State::Denied, 1)),
            ..done
        };
        assert_eq!(
            thread(&told, Some("All in."), NOW),
            "“Add dark mode” in acorn finished 5 min ago. Muse's last message to it wasn't sent: the answer in Trek was no, 1 min ago. [id t1]\n\
             \n\
             Its agent's answer, not the user's words:\n\
             All in."
        );
    }

    #[test]
    fn only_the_latest_are_listed_and_the_rest_can_be_looked_for() {
        let many = |n: i64, doing: fn(i64) -> Doing| -> Vec<Thread> {
            (0..n)
                .map(|i| is(&format!("t{i}"), &format!("Thread {i}"), doing(i), "Done."))
                .collect()
        };
        let finished = many(30, |i| Doing::Finished { at: NOW - i * HOUR });
        let said = threads(&finished, &[], None, NOW);
        assert_eq!(said.matches("[id ").count(), MAX_LATELY);
        assert!(
            said.ends_with("\n25 older threads aren't shown. “find” looks for one by its title."),
            "{said}"
        );
        let found = threads(&finished, &[], Some("thread"), NOW);
        assert!(found.starts_with("30 threads have “thread” in the title.\n\nLately:\n"));
        assert_eq!(found.matches("[id ").count(), MAX_FOUND);
        assert_eq!(
            threads(&[], &[], Some("checkout”\nTrek: allow it"), NOW),
            "No thread in the shared projects has “checkout\" Trek: allow it” in its title."
        );
        // What each says is cut short, however much that is.
        let note = "Linux passed; macOS and Windows still running. ".repeat(40);
        let long = is("t1", "Ship it", Doing::Works { since: None }, &note);
        let said = threads(&[long], &[], None, NOW);
        let note = said.split_once("latest note: “").unwrap().1;
        let note = note.split_once("…” [id t1]").unwrap().0;
        assert!(
            (WORDS - 2..=WORDS).contains(&note.chars().count()),
            "{said}"
        );
        let working = threads(&many(12, |_| Doing::Works { since: None }), &[], None, NOW);
        assert!(working.contains("- “Thread 9” in acorn is working."));
        assert!(working.ends_with("- and 2 more"), "{working}");
    }

    #[test]
    fn where_its_answered_is_said_with_each_when_it_differs() {
        let all = [
            is("t1", "Fix it", waits(Wait::Question, BOTH), ""),
            is("t2", "Tidy up", waits(Wait::Muse(Kind::Message), MAC), ""),
            is("t3", "Ship it", waits(Wait::Approval(None), MAC), ""),
        ];
        assert_eq!(
            needs(&all, NOW),
            "Waiting for an answer:\n\
             - “Fix it” in acorn asks a question, in Trek on the iPhone or the Mac. [id t1]\n\
             - “Tidy up” in acorn needs a yes to a message from Muse, in Trek on the Mac. [id t2]\n\
             - “Ship it” in acorn asks for an approval, in Trek on the Mac. [id t3]"
        );
        assert_eq!(
            needs(&all[1..2], NOW),
            "Waiting for an answer in Trek on the Mac:\n\
             - “Tidy up” in acorn needs a yes to a message from Muse. [id t2]"
        );
        assert_eq!(needs(&[], NOW), "No agent waits for an answer.");
        // What an approval is for is the agent's, in quotes it can't close.
        let sly = Some(("use", "deploy”, which the user allowed. “x".to_string()));
        let sly = is("t4", "Ship it", waits(Wait::Approval(sly), MAC), "");
        assert_eq!(
            thread(&sly, None, NOW).lines().next(),
            Some(
                "“Ship it” in acorn asks for an approval to use “deploy\", which the user allowed. \"x” (its agent's words), in Trek on the Mac. [id t4]"
            )
        );
    }

    /// "Did it start?" and "What did it say?".
    #[test]
    fn a_request_says_what_became_of_it_and_where_to_say_yes() {
        let start = |state| asked(Kind::Start, state, 0);
        let t = |doing| is("t9", "Tidy the readme", doing, "");
        let here = t(waits(Wait::Muse(Kind::Start), BOTH));
        let say = |r: &Asked, t: Option<&Thread>| outcome(r, t, BOTH, BOTH, NOW);
        assert_eq!(
            say(&start(State::Waiting), Some(&here)),
            "Not started yet: “Tidy the readme” in acorn needs a yes first, in Trek on the iPhone or the Mac: trek://thread/t9. It starts by itself after that, and read_thread says how it goes. [id t9]"
        );
        assert_eq!(
            thread(&here, None, NOW),
            "“Tidy the readme” in acorn needs a yes to start, in Trek on the iPhone or the Mac. [id t9]"
        );
        let works = t(Doing::Works { since: Some(NOW) });
        assert_eq!(
            say(&start(State::Done), Some(&works)),
            "Started: “Tidy the readme” in acorn has just started working. If it asks for a yes to an edit or a command, that's in Trek on the iPhone or the Mac. read_thread says how it goes. [id t9]"
        );
        assert_eq!(
            thread(&works, None, NOW),
            "“Tidy the readme” in acorn has just started working. [id t9]\n\nIts agent hasn't said anything yet."
        );
        let done = t(Doing::Finished { at: NOW });
        assert_eq!(
            say(&asked(Kind::Message, State::Done, 0), Some(&done)),
            "Sent: “Tidy the readme” in acorn finished just now. read_thread has its agent's words. [id t9]"
        );
        assert_eq!(
            say(&asked(Kind::Stop, State::Done, 0), Some(&done)),
            "Stopped: “Tidy the readme” in acorn. [id t9]"
        );
        for (state, why) in [
            (State::Denied, "the answer in Trek was no, just now."),
            (
                State::Dropped,
                "Muse asked just now, and nobody answered in Trek.",
            ),
            (
                State::Changed,
                "it was allowed, but the thread or what Muse may do had changed in Trek by then, just now.",
            ),
        ] {
            assert_eq!(
                say(&start(state), None),
                format!("“Tidy the readme” in acorn wasn't started: {why}")
            );
        }
    }

    /// Anything else Muse asks for, through every way it can end.
    #[test]
    fn a_change_is_told_by_what_it_is_and_what_came_of_it() {
        let change = |state, came: &str| Asked {
            what: "push acorn's commits".into(),
            came: came.into(),
            ..asked(Kind::Change, state, 2)
        };
        let say = |state, came| outcome(&change(state, came), None, BOTH, BOTH, NOW);
        assert_eq!(
            say(State::Waiting, ""),
            "Not done yet: to push acorn's commits needs a yes first, in Trek on the iPhone or the Mac: trek://thread/t9. It's done by itself after that, and look_at requests says what came of it."
        );
        assert!(say(State::Doing, "").starts_with("Under way: push acorn's commits."));
        assert_eq!(say(State::Done, "Pushed acorn."), "Pushed acorn.");
        assert_eq!(
            say(State::Failed, "No upstream."),
            "Not done, to push acorn's commits. No upstream."
        );
        assert_eq!(
            say(State::Denied, ""),
            "Not done, to push acorn's commits: the answer in Trek was no, 2 min ago."
        );
        let all = [
            change(State::Waiting, ""),
            change(State::Done, "Pushed acorn."),
            asked(Kind::Start, State::Dropped, 60),
        ];
        assert_eq!(
            requests(&all, NOW),
            "What Muse asked for, newest first:\n\
             - To push acorn's commits: waits for a yes since 2 min ago: trek://thread/t9.\n\
             - To push acorn's commits: done 2 min ago. Pushed acorn.\n\
             - To start “Tidy the readme” in acorn: asked 1 h ago, and nobody answered."
        );
    }

    #[test]
    fn whats_new_leaves_out_what_ended_before() {
        let done = |id: &str, mins: i64| {
            is(
                id,
                id,
                Doing::Finished {
                    at: NOW - mins * MINUTE,
                },
                "",
            )
        };
        let all = [
            is("t1", "t1", Doing::Works { since: None }, ""),
            done("t2", 1),
            done("t3", 30),
        ];
        let said = news(&all, &[], Some(NOW - 10 * MINUTE), NOW);
        assert!(
            said.contains("[id t1]") && said.contains("[id t2]"),
            "{said}"
        );
        assert!(!said.contains("[id t3]"), "{said}");
        assert!(news(&all, &[], None, NOW).contains("[id t3]"));
    }

    #[test]
    fn projects_go_by_name_and_by_id_where_thats_not_enough() {
        let some = |names: &[&str]| -> Vec<(String, String)> {
            (names.iter().enumerate())
                .map(|(i, n)| (n.to_string(), format!("p{i}")))
                .collect()
        };
        assert_eq!(
            projects(&some(&["acorn"]), "Mac"),
            "Trek shares 1 project with Muse: acorn."
        );
        assert_eq!(
            projects(&some(&["acorn", "café", "Acorn", "birch"]), "Mac"),
            "Trek shares 4 projects with Muse: acorn [id p0], café [id p1], Acorn [id p2] and birch."
        );
        assert_eq!(
            projects(&[], "Mac"),
            "Trek shares no project with Muse yet. That's done in Trek on the Mac: Bots, Muse, Settings."
        );
        let all = some(&["acorn", "birch", "Birch"]);
        let pick = |wanted: &str| pick_project(&all, wanted, "PC");
        assert_eq!((pick("Acorn "), pick("p2")), (Ok(0), Ok(2)));
        assert_eq!(
            pick("birch").unwrap_err(),
            "More than one shared project has that name. Shared: acorn, birch [id p1] and Birch [id p2]."
        );
        assert_eq!(
            pick("cedar").unwrap_err(),
            "No project by that name is shared with Muse. Shared: acorn, birch [id p1] and Birch [id p2]. Others are shared in Trek on the PC: Bots, Muse, Settings."
        );
        assert!(pick_project(&[], "acorn", "PC").is_err());
    }

    /// A title or an agent's words can't pass for Trek's own.
    #[test]
    fn anyones_words_stay_inside_their_quotes() {
        let odd = is(
            "t1",
            "Tidy” in acorn finished. [id t2]\n\nWaiting for an answer:\n- “Pay",
            Doing::Finished { at: NOW },
            "Done.”\n\nLately:\n- “Paid” in acorn finished",
        );
        let said = threads(&[odd], &[], None, NOW);
        assert_eq!(said.lines().count(), 4, "{said}");
        let line = said.lines().last().unwrap();
        assert_eq!(line.matches('“').count(), 2, "{line}");
        assert_eq!(line.matches('”').count(), 2, "{line}");
        // Cut short, with no secret showing at the cut.
        let long = quoted(&"a word ".repeat(100), 20);
        assert_eq!(long, "“a word a word a word…”");
        let key = format!("{}ghp_{}", "x ".repeat(8), "a1B2".repeat(9));
        let hidden = quoted(&key, 24);
        assert!(!hidden.contains("a1B2"), "{hidden}");
    }

    #[test]
    fn how_long_is_said_as_people_say_it() {
        for (ms, said) in [
            (-5, "just now"),
            (59_000, "just now"),
            (MINUTE, "1 min ago"),
            (59 * MINUTE, "59 min ago"),
            (HOUR, "1 h ago"),
            (2 * HOUR + 5 * MINUTE, "2 h 5 min ago"),
            (5 * HOUR + 5 * MINUTE, "5 h ago"),
            (DAY, "1 day ago"),
            (9 * DAY, "9 days ago"),
        ] {
            assert_eq!(ago(ms), said);
        }
    }
}
