//! The small card beside a thread's row: its title whole, then a line for each thing its row only
//! has an icon for, under the same icon (how it stands, its pull request, its branch, the computer
//! it's on, a message not sent), then which of its sub-agents need the user, which are working and
//! for how long, and what its agent left running in the background, in words. It opens when the
//! pointer rests on the row, or with the right arrow key from it; an entry goes to that sub-agent.
//!
//! `Card` is what it says (tested below, state by state); `render` draws it. `Sidebar` opens and
//! closes it (`Peek`).

use super::look::Mark;
use super::{Sidebar, look};
use crate::fluent;
use crate::palette;
use crate::scale::{radius, text};
use crate::ui::{self, KeyboardReachable as _};
use crate::workspace::attention::{Why, is_sentence};
use crate::workspace::resume::ResumeState;
use crate::workspace::sub_agents::AtWork;
use gpui_kit::base::{Align, POPUP_PRIORITY, Placement, Positioner};
use gpui_kit::component::{ActiveTheme as _, Icon, StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;
use trek_agents::BackgroundKind;
use trek_core::store::Thread;
use trek_core::{AgentId, RunState};
use trek_i18n::t;

/// Entries the card shows: what a glance takes in. The rest are counted.
const SHOWN: usize = 6;
/// Kinds of background work it names. The rest are counted.
const KINDS: usize = 2;
const WIDTH: f32 = 300.;
/// From a row's right edge to the card: just past the sidebar's.
const GAP: f32 = 12.;
/// How long the pointer rests on a row before the card opens, and how long it may be off both
/// (on its way from one to the other) before it closes.
const OPEN_DELAY: Duration = Duration::from_millis(450);
const CLOSE_DELAY: Duration = Duration::from_millis(200);

/// One sub-agent at work.
#[derive(Debug, Clone, PartialEq)]
pub struct Worker {
    /// Its row in the thread's transcript.
    pub row: String,
    /// Its own thread, for one Trek runs.
    pub child: Option<String>,
    pub agent: AgentId,
    pub model: Option<String>,
    /// What it was sent to do, on one line.
    pub name: String,
    /// It waits on the user.
    pub needs_you: bool,
    /// What for ("Run cargo test?"), when it's known here.
    pub asks: Option<String>,
    pub elapsed: Duration,
}

impl Worker {
    pub fn new(a: AtWork, asks: Option<String>) -> Self {
        // A name starts with its model ("Sol: Review the cache"), which its logo and what a
        // screen reader hears say already.
        let name = a
            .model
            .as_ref()
            .and_then(|m| a.name.strip_prefix(m.as_str())?.strip_prefix(": "))
            .unwrap_or(&a.name);
        Self {
            name: one_line(name),
            row: a.row,
            child: a.child,
            agent: a.agent,
            model: a.model,
            needs_you: a.needs_you,
            asks,
            elapsed: a.elapsed,
        }
    }

    /// What tells it from the others, for as long as it works.
    fn key(&self) -> &str {
        match self.row.is_empty() {
            true => &self.name,
            false => &self.row,
        }
    }

    /// "Review the cache, Sol on Codex, 4 minutes": as a screen reader hears it.
    fn spoken(&self) -> String {
        let agent = self.agent.display_name();
        let who = match &self.model {
            Some(m) if *m != agent => t!("workers-model-on", m = m, agent = agent),
            _ => agent,
        };
        let state = match (&self.asks, self.needs_you) {
            (Some(asks), true) => t!("workers-spoken-asks", asks = asks),
            (None, true) => t!("workers-spoken-needs-you"),
            _ => t!("workers-spoken-working", time = spoken_time(self.elapsed)),
        };
        format!("{}, {who}, {state}", self.name)
    }
}

/// One thing the agent left running in the background.
#[derive(Debug, Clone, PartialEq)]
pub struct Job {
    /// The command, or what the agent calls it.
    pub title: String,
    pub kind: BackgroundKind,
    /// `None`: another machine's, which doesn't say.
    pub elapsed: Option<Duration>,
}

/// What a thread has at work.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Work {
    pub workers: Vec<Worker>,
    pub jobs: Vec<Job>,
}

impl Work {
    pub fn is_empty(&self) -> bool {
        self.workers.is_empty() && self.jobs.is_empty()
    }
}

/// Sub-agents in one state: "2 sub-agents need you", then who.
#[derive(Debug, PartialEq)]
pub struct Group {
    pub needs_you: bool,
    pub label: String,
    pub workers: Vec<Worker>,
    /// "9 more", for those not shown.
    pub more: Option<String>,
}

/// The icon a line of the card starts with: the one the thread's row has for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sign {
    Stands(Mark),
    PullRequest,
    Branch,
    Computer,
    Unsent,
}

/// One thing about the thread, on a line of its own: "Pull request #128", then "Ready to merge".
#[derive(Debug, Clone, PartialEq)]
pub struct Fact {
    pub sign: Sign,
    pub words: String,
    pub note: Option<String>,
}

impl Fact {
    pub fn new(sign: Sign, words: impl Into<String>) -> Self {
        Self {
            sign,
            words: words.into(),
            note: None,
        }
    }

    pub fn note(mut self, note: impl Into<String>) -> Self {
        self.note = Some(note.into());
        self
    }
}

/// What the card says, top to bottom.
#[derive(Debug, Default, PartialEq)]
pub struct Card {
    /// The thread's title, whole: its row may have cut it short.
    pub title: String,
    pub facts: Vec<Fact>,
    pub groups: Vec<Group>,
    /// Those of this turn that are over: "1 failed" and "2 finished".
    pub failed: Option<String>,
    pub finished: Option<String>,
    /// What runs in the background: "Dev server, 2 test runs and 3 more".
    pub background: Option<String>,
    /// How long it has, for just one.
    pub background_for: Option<Duration>,
    /// When the thread last changed ("2h ago"), unless it's at work: its row has room for that only
    /// while it's quiet.
    pub when: Option<String>,
    /// Who runs the thread: "Claude Code · Opus 5.5".
    pub runs: String,
}

impl Card {
    pub fn new(title: String, facts: Vec<Fact>, runs: String, work: Work) -> Self {
        let (mut needs, mut working): (Vec<Worker>, Vec<Worker>) =
            work.workers.into_iter().partition(|w| w.needs_you);
        // The longest at it first: those hold their places as others come and go.
        needs.sort_by_key(|w| std::cmp::Reverse(w.elapsed));
        working.sort_by_key(|w| std::cmp::Reverse(w.elapsed));
        let mut room = SHOWN;
        let mut named = false;
        let mut group = |workers: Vec<Worker>, needs_you: bool| {
            let n = workers.len();
            // The first heading says what's counted; the next counts the same.
            let who = if named {
                n.to_string()
            } else {
                t!("workers-count", count = n)
            };
            named |= n > 0;
            // Never "1 more": it takes the line its name would.
            let shown = if n <= room + 1 { n } else { room };
            room = room.saturating_sub(shown);
            (n > 0).then(|| Group {
                needs_you,
                label: if needs_you {
                    t!("workers-need-you", count = n, who = who)
                } else {
                    t!("workers-working", who = who)
                },
                workers: workers.into_iter().take(shown).collect(),
                more: (0 < shown && shown < n).then(|| t!("workers-more", count = n - shown)),
            })
        };
        let groups: Vec<Group> = [group(needs, true), group(working, false)]
            .into_iter()
            .flatten()
            .collect();
        Self {
            title,
            facts,
            groups,
            failed: None,
            finished: None,
            background_for: match &work.jobs[..] {
                [one] => one.elapsed,
                _ => None,
            },
            background: background_words(&work.jobs),
            when: None,
            runs,
        }
    }

    /// With how many of its sub-agents are over this turn. Nothing once they all are: the thread
    /// says how it went.
    pub fn with_ended(mut self, finished: usize, failed: usize) -> Self {
        if self.groups.is_empty() {
            return self;
        }
        self.failed = (failed > 0).then(|| t!("workers-failed", failed = failed));
        self.finished = (finished > 0).then(|| t!("workers-finished", finished = finished));
        self
    }

    /// The card in one breath, for a screen reader on the thread's row (which has said its title).
    pub fn spoken(&self) -> String {
        let mut out: Vec<String> = (self.facts.iter())
            .map(|f| match &f.note {
                Some(note) => format!("{}, {note}", f.words),
                None => f.words.clone(),
            })
            .collect();
        for g in &self.groups {
            let names: Vec<&str> = g.workers.iter().map(|w| w.name.as_str()).collect();
            let mut line = g.label.clone();
            if !names.is_empty() {
                line = format!("{line}: {}", names.join(", "));
            }
            if let Some(more) = &g.more {
                line = t!("workers-and-more", line = line, more = more);
            }
            out.push(line);
        }
        out.extend(
            self.background
                .as_ref()
                .map(|b| t!("workers-spoken-background", b = b)),
        );
        out.push(self.runs.clone());
        out.extend(self.when.clone());
        out.join(". ")
    }

    pub fn workers(&self) -> impl Iterator<Item = &Worker> {
        self.groups.iter().flat_map(|g| &g.workers)
    }
}

/// A name on one line: an agent can be sent off with a whole brief, whose first line says what for.
fn one_line(name: &str) -> String {
    name.lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .map_or_else(
            || t!("workers-one"),
            |line| line.split_whitespace().collect::<Vec<_>>().join(" "),
        )
}

/// A length of time at a glance: whole minutes, so the card doesn't tick.
fn briefly(d: Duration) -> String {
    match d.as_secs() / 60 {
        0 => "<1m".into(),
        m @ 1..60 => format!("{m}m"),
        m if m % 60 == 0 => format!("{}h", m / 60),
        m => format!("{}h {}m", m / 60, m % 60),
    }
}

fn spoken_time(d: Duration) -> String {
    let minutes = |n: u64| t!("workers-minutes", count = n);
    let hours = |n: u64| t!("workers-hours", count = n);
    match d.as_secs() / 60 {
        0 => t!("workers-under-a-minute").into(),
        m @ 1..60 => minutes(m),
        m if m % 60 == 0 => hours(m / 60),
        m => format!("{} {}", hours(m / 60), minutes(m % 60)),
    }
}

/// What the background work is, in words and never as command lines: each kind once with how many
/// ("Dev server, 2 test runs and 1 command"), what can't be told apart last.
fn background_words(jobs: &[Job]) -> Option<String> {
    let mut kinds: Vec<(JobKind, usize)> = vec![];
    for job in jobs {
        let kind = JobKind::of(job);
        match kinds.iter_mut().find(|(k, _)| *k == kind) {
            Some((_, n)) => *n += 1,
            None => kinds.push((kind, 1)),
        }
    }
    kinds.sort_by_key(|(k, _)| matches!(k, JobKind::Command | JobKind::Task));
    // As with sub-agents, never "1 more" for a kind there's room to name.
    let shown = if kinds.len() <= KINDS + 1 {
        kinds.len()
    } else {
        KINDS
    };
    let mut parts: Vec<String> = kinds[..shown].iter().map(|(k, n)| k.words(*n)).collect();
    let rest: usize = kinds[shown..].iter().map(|(_, n)| n).sum();
    if rest > 0 {
        // Kept on one line, so no "more" stands alone on the next.
        parts.push(t!("job-more", count = rest));
    }
    let last = parts.pop()?;
    let line = if parts.is_empty() {
        last
    } else {
        t!("workers-list", some = parts.join(", "), last = last)
    };
    Some(capitalized(&line))
}

/// What a background command is for.
#[derive(Debug, Clone, PartialEq)]
enum JobKind {
    /// The agent's own words for it ("Wait for the release build").
    Said(String),
    DevServer,
    TestWatcher,
    Tests,
    Build,
    Checks,
    Log,
    Timer,
    Watcher,
    Command,
    Task,
}

impl JobKind {
    fn of(job: &Job) -> Self {
        let title = job.title.trim();
        if in_words(title) && is_sentence(title) {
            return JobKind::Said(title.to_string());
        }
        if let Some(kind) = Self::of_command(title, job.kind == BackgroundKind::Monitor) {
            return kind;
        }
        match job.kind {
            // What an agent watches, it names.
            BackgroundKind::Monitor if in_words(title) => JobKind::Said(title.to_string()),
            BackgroundKind::Monitor => JobKind::Watcher,
            BackgroundKind::Other if in_words(title) => JobKind::Said(title.to_string()),
            BackgroundKind::Other | BackgroundKind::Agent => JobKind::Task,
            BackgroundKind::Shell => JobKind::Command,
        }
    }

    /// Read from the programs a command line runs, each at the head of its part of it (`cd app &&
    /// PORT=1 npm run dev | tee log`): `None` unless it's plain.
    fn of_command(command: &str, watched: bool) -> Option<Self> {
        let runs = commands(command);
        if let [only] = &runs[..]
            && only[0] == "sleep"
        {
            return Some(JobKind::Timer);
        }
        // `npm run dev && npm test` is one job: what it's most for.
        runs.iter()
            .filter_map(|run| Self::of_run(run, watched))
            .min_by_key(|kind| match kind {
                JobKind::Checks => 0,
                JobKind::Tests | JobKind::TestWatcher => 1,
                JobKind::Build => 2,
                JobKind::DevServer => 3,
                _ => 4,
            })
    }

    /// What one program, with what it's given, is for.
    fn of_run(run: &[String], watched: bool) -> Option<Self> {
        let words: Vec<&str> = run.iter().map(String::as_str).collect();
        let (&program, args) = words.split_first()?;
        let program = program.rsplit('/').next().unwrap_or(program);
        let sub = args.first().copied().unwrap_or_default();
        let given = |word: &str| args.contains(&word);
        // `npm test`, `pnpm run build:web`.
        let script = match (program, args) {
            ("npm" | "pnpm" | "yarn" | "bun", ["run", name, ..] | [name, ..]) => {
                name.split(':').next().unwrap_or(name)
            }
            _ => "",
        };
        let tests = match program {
            "cargo" => {
                matches!(sub, "test" | "nextest")
                    || sub == "watch" && args.iter().any(|a| a.split(' ').any(|w| w == "test"))
            }
            "go" | "swift" => sub == "test",
            "make" | "gradle" | "gradlew" | "ninja" => matches!(sub, "test" | "check"),
            "xcodebuild" => given("test"),
            "pytest" | "jest" | "vitest" | "rspec" | "phpunit" => true,
            _ => matches!(script, "test" | "tests"),
        };
        if tests {
            return Some(if watched || watches(run) {
                JobKind::TestWatcher
            } else {
                JobKind::Tests
            });
        }
        match (program, sub) {
            ("gh", "run") => return Some(JobKind::Checks),
            ("gh", "pr") if args.get(1) == Some(&"checks") => return Some(JobKind::Checks),
            ("make" | "gradle" | "gradlew", "dev" | "serve" | "run" | "start") => {
                return Some(JobKind::DevServer);
            }
            ("cargo", "build" | "check" | "clippy")
            | ("go" | "swift" | "docker" | "vite" | "next", "build")
            | ("xcodebuild" | "make" | "gradlew" | "gradle" | "ninja", _) => {
                return Some(JobKind::Build);
            }
            ("next", "dev" | "start")
            | ("wrangler", "dev")
            | ("rails", "server" | "s")
            | ("flask", "run")
            | ("vite" | "uvicorn" | "http.server" | "http-server" | "live-server", _) => {
                return Some(JobKind::DevServer);
            }
            ("tail", _) if given("-f") || given("-F") => return Some(JobKind::Log),
            ("log", "stream") => return Some(JobKind::Log),
            _ => {}
        }
        match script {
            "build" => Some(JobKind::Build),
            "dev" | "start" | "serve" | "preview" => Some(JobKind::DevServer),
            _ if given("runserver") => Some(JobKind::DevServer),
            _ => None,
        }
    }

    fn words(&self, n: usize) -> String {
        match self {
            JobKind::Said(words) if n == 1 => words.clone(),
            JobKind::Said(words) => format!("{words} ({n})"),
            // Several still say one thing.
            JobKind::Checks => t!("job-checks"),
            JobKind::DevServer => t!("job-dev-server", count = n),
            JobKind::TestWatcher => t!("job-test-watcher", count = n),
            JobKind::Tests => t!("job-tests", count = n),
            JobKind::Build => t!("job-build", count = n),
            JobKind::Log => t!("job-log", count = n),
            JobKind::Timer => t!("job-timer", count = n),
            JobKind::Watcher => t!("job-watcher", count = n),
            JobKind::Command => t!("job-command", count = n),
            JobKind::Task => t!("job-task", count = n),
        }
    }
}

/// How long a background command goes on, as far as its words tell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lasts {
    /// A build, a test run, a CI watch: it ends by itself.
    UntilDone,
    /// A dev server, a file watcher, a log followed: until someone stops it.
    ForGood,
    Unknown,
}

/// How long `command` goes on (or `title`, all that's known of one whose call isn't in the
/// transcript). Of several programs in one line, one that runs for good decides. `serves`: its
/// output said where it's served ([`says_where_its_served`]).
pub fn lasts(title: &str, command: Option<&str>, kind: BackgroundKind, serves: bool) -> Lasts {
    let line = command.unwrap_or(title);
    let (runs, endless) = read(line);
    // That an agent keeps an eye on it doesn't make a test run start over.
    let kinds: Vec<_> = runs.iter().map(|run| JobKind::of_run(run, false)).collect();
    let for_good = |(run, kind): (&Vec<String>, &Option<JobKind>)| match kind {
        Some(JobKind::Checks) => false,
        Some(JobKind::DevServer | JobKind::TestWatcher | JobKind::Log | JobKind::Watcher) => true,
        // Of what it's given only this counts: a package can be called `server`.
        Some(JobKind::Tests | JobKind::Build) => watches(run),
        _ => runs_for_good(run),
    };
    if endless || runs.iter().zip(&kinds).any(for_good) {
        return Lasts::ForGood;
    }
    if kinds
        .iter()
        .flatten()
        .any(|k| matches!(k, JobKind::Tests | JobKind::Build | JobKind::Checks))
    {
        return Lasts::UntilDone;
    }
    // What an agent keeps an eye on is a watcher unless it's plainly a job.
    if kind == BackgroundKind::Monitor || serves {
        return Lasts::ForGood;
    }
    Lasts::Unknown
}

/// A command's output says where it's served: a server, under a name of its own (`./start.sh`).
pub fn says_where_its_served(output: &str) -> bool {
    ["://localhost:", "://127.0.0.1:", "://0.0.0.0:", "://[::1]:"]
        .iter()
        .any(|at| output.contains(at))
}

/// It does its job again each time a file changes: `--watch`, `make watch`, `npm run test:watch`.
fn watches(run: &[String]) -> bool {
    let words: Vec<&str> = run.iter().map(String::as_str).collect();
    let Some((program, args)) = words.split_first() else {
        return false;
    };
    ["--watch", "--watchAll"].iter().any(|w| args.contains(w))
        || args.first() == Some(&"watch")
        || script(program, args).is_some_and(|name| name.split([':', '-']).any(|w| w == "watch"))
}

/// The script of the project's own that `npm run …` or its like runs.
fn script<'a>(program: &str, args: &[&'a str]) -> Option<&'a str> {
    let runner = matches!(program, "npm" | "pnpm" | "yarn" | "bun");
    let name = args.iter().find(|a| **a != "run" && !a.starts_with('-'));
    name.copied().filter(|_| runner)
}

/// Programs, and ways to run others, that go on until they're stopped, past those `JobKind` names.
fn runs_for_good(run: &[String]) -> bool {
    let words: Vec<&str> = run.iter().map(String::as_str).collect();
    let Some((program, args)) = words.split_first() else {
        return false;
    };
    let program = program.rsplit('/').next().unwrap_or(program);
    let sub = args.first().copied().unwrap_or_default();
    let given = |word: &str| args.contains(&word);
    // `-f`, alone or among others (`-fn`, `-100f`), as `tail` and the logs' readers take it, or
    // `--follow`, `--follow=name`.
    let follows = args
        .iter()
        .filter_map(|a| a.strip_prefix("--follow"))
        .any(|how| how.is_empty() || how.starts_with('=') && how != "=false")
        || args
            .iter()
            .any(|a| a.starts_with('-') && !a.starts_with("--") && a.contains(['f', 'F']));
    match program {
        // They only go somewhere, or work on files, whatever those are called (`cd server`).
        "cd" | "pushd" | "mkdir" | "ls" | "cp" | "mv" | "rm" | "cat" | "echo" | "touch" | "git"
        | "grep" | "rg" | "find" | "test" => return false,
        "watchexec" | "nodemon" | "entr" | "fswatch" | "ngrok" | "cloudflared" | "caddy"
        | "nginx" | "redis-server" | "postgres" | "mysqld" | "mongod" => return true,
        "tail" | "journalctl" => return follows,
        "docker" | "docker-compose" | "podman" | "kubectl" if given("logs") => return follows,
        "docker" | "docker-compose" | "podman" if given("up") => {
            return !given("-d") && !given("--detach");
        }
        "kubectl" => return given("port-forward") || given("proxy"),
        "php" if given("-S") => return true,
        "tsc" if given("-w") => return true,
        _ => {}
    }
    // What it's told to do comes first, or after what it runs (`python manage.py runserver`): not
    // what a flag names (`-p server`).
    let mut told = args.iter().take(2).take_while(|a| !a.starts_with('-'));
    watches(run)
        || told.any(|a| matches!(*a, "serve" | "server" | "runserver"))
        || sub == "dev"
        || script(program, args).is_some_and(|name| {
            name.split([':', '-'])
                .any(|w| matches!(w, "dev" | "serve" | "start"))
        })
}

/// The programs a command line runs, each with what it's given: its parts, without what only
/// leads to a program (`FOO=1`, `until`, `nice -n 10`, `lockf -k <file>`, `sh -c '…'`).
fn commands(line: &str) -> Vec<Vec<String>> {
    read(line).0
}

/// [`commands`], and whether one of its loops never ends: `while true` with no way out.
fn read(line: &str) -> (Vec<Vec<String>>, bool) {
    let mut parts: Vec<Vec<String>> = vec![vec![]];
    let (mut word, mut quote, mut begun) = (String::new(), None, false);
    let mut comment = false;
    let mut chars = line.chars().chain([';']).peekable();
    while let Some(c) = chars.next() {
        if comment && c != '\n' {
            continue;
        }
        comment = false;
        // `\"` is a quote like any other letter. Not `C:\Users`: there it's only itself.
        let escapes = match quote {
            Some('"') => "\"\\$`\n",
            Some(_) => "",
            None => "\"'\\$` \n&;|()#",
        };
        if c == '\\'
            && let Some(next) = chars.next_if(|n| escapes.contains(*n))
        {
            // At the end of a line it only carries the line on.
            if next != '\n' {
                word.push(next);
            }
            continue;
        }
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => word.push(c),
            None if c == '"' || c == '\'' => (quote, begun) = (Some(c), true),
            None if c == '#' && word.is_empty() && !begun => comment = true,
            None if c.is_whitespace() || "&;|()`".contains(c) => {
                if begun || !word.is_empty() {
                    parts
                        .last_mut()
                        .expect("one")
                        .push(std::mem::take(&mut word));
                    begun = false;
                }
                if !c.is_whitespace() || c == '\n' {
                    parts.push(vec![]);
                }
            }
            None => word.push(c),
        }
    }
    let mut out = vec![];
    // A loop with nothing to end it, a way out of one, and an endless one in a shell's own line.
    let (mut loops, mut leaves, mut endless) = (false, false, false);
    for part in parts {
        let mut words = part.into_iter().peekable();
        let (mut wrapped, mut lock) = (false, false);
        while let Some(w) = words.peek() {
            let name = w.rsplit('/').next().unwrap_or(w).to_string();
            let leads = match name.as_str() {
                "until" | "while" | "if" | "do" | "then" | "else" | "elif" | "time" | "exec"
                | "!" | "{" => true,
                "nohup" | "nice" | "env" | "sudo" | "timeout" | "caffeinate" | "lockf"
                | "flock" | "npx" | "bunx" | "python" | "python3" | "node" => {
                    wrapped = true;
                    lock = matches!(name.as_str(), "lockf" | "flock");
                    true
                }
                // `PORT=5173`, and a wrapper's own options, numbers and lock file.
                _ => {
                    w.split_once('=')
                        .is_some_and(|(k, _)| k.chars().all(|c| c.is_alphanumeric() || c == '_'))
                        || wrapped
                            && (w.starts_with('-')
                                || w.starts_with(|c: char| c.is_ascii_digit())
                                    && w.trim_end_matches(['s', 'm', 'h'])
                                        .chars()
                                        .all(|c| c.is_ascii_digit())
                                || std::mem::take(&mut lock))
                }
            };
            if !leads {
                break;
            }
            words.next();
            loops |= name == "while"
                && matches!(
                    words.peek().map(String::as_str),
                    Some("true" | ":" | "sleep" | "1")
                );
        }
        let run: Vec<String> = words.collect();
        let Some((program, args)) = run.split_first() else {
            continue;
        };
        // A shell given its commands as one word: `bash -l -c '…'`.
        let shell = matches!(program.rsplit('/').next(), Some("sh" | "bash" | "zsh"));
        let flag = |a: &String| a.starts_with('-') && !a.starts_with("--") && a.ends_with('c');
        // Only its own options come before: `bash build.sh -c release` runs a script.
        let own = |i: usize| args[i].starts_with('-') || i > 0 && args[i - 1].ends_with('o');
        let inner = (args.iter().position(flag))
            .filter(|&at| (0..at).all(own))
            .and_then(|i| args.get(i + 1));
        if let Some(inner) = inner.filter(|_| shell) {
            let (runs, inner_endless) = read(inner);
            out.extend(runs);
            endless |= inner_endless;
        } else {
            leaves |= matches!(program.as_str(), "break" | "exit");
            out.push(run);
        }
    }
    (out, endless || loops && !leaves)
}

/// It reads as words, not as a command line: short, with nothing only a shell would want, and no
/// file named.
fn in_words(title: &str) -> bool {
    let file = |word: &str| {
        word.rsplit_once('.')
            .is_some_and(|(_, ext)| ext.starts_with(char::is_alphabetic))
    };
    title.contains(' ')
        && !title.split(' ').any(file)
        && title.chars().count() <= 60
        && !title.contains(" -")
        && !title.contains(|c: char| c.is_control() || "|&;<>$`=\\/{}[]*~\"".contains(c))
}

fn capitalized(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(c) => c.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// The card's place in the sidebar: whose it is, and what keeps it open.
pub(super) struct Peek {
    /// The thread whose card is open.
    open: Option<String>,
    /// The row under the pointer, of those with a card.
    row: Option<String>,
    /// The pointer is on the card.
    inside: bool,
    /// The keys are in it: what had them before, to give them back.
    keys: Option<Option<FocusHandle>>,
    /// The card, and each of its entries by its sub-agent (`Worker::key`): the keys stay with one
    /// as others come and go around it.
    focus: FocusHandle,
    entries: HashMap<String, FocusHandle>,
    /// Which entry had the keys when last drawn.
    keys_at: usize,
    /// Opens or closes it, after its delay.
    due: Option<Task<()>>,
    /// Where each row with a card was last drawn.
    rows: Rc<RefCell<HashMap<String, Bounds<Pixels>>>>,
}

impl Peek {
    pub(super) fn new(cx: &mut App) -> Self {
        Self {
            open: None,
            row: None,
            inside: false,
            keys: None,
            focus: cx.focus_handle(),
            entries: HashMap::new(),
            keys_at: 0,
            due: None,
            rows: Default::default(),
        }
    }

    /// The pointer is on the card: while it moves there the rows hold still, so the card stays
    /// where it is.
    pub(super) fn in_use(&self) -> bool {
        self.open.is_some() && self.inside
    }
}

impl Sidebar {
    /// What `t`'s card says. `no_folder`: [`look::no_folder`], as its row has it.
    pub(super) fn thread_card(&self, t: &Thread, work: Work, no_folder: bool, cx: &App) -> Card {
        let facts = self.facts(t, &work, no_folder, cx);
        let title = if look::is_study(t, &self.study_dir) {
            look::study_title(&t.title).0.to_string()
        } else {
            t.title.clone()
        };
        let at_work = t.run_state == RunState::Working || !work.workers.is_empty();
        Card {
            when: (!at_work).then(|| crate::time::in_a_sentence(t.updated_at)),
            ..Card::new(title, facts, self.runs(t, cx), work)
        }
    }

    /// A line for each thing `t`'s row has an icon for, in words, with the names the row leaves out
    /// (its branch, its computer). Its worktree has one of its own beside its pull request's, which
    /// has the icon's place on the row. How it stands comes first.
    fn facts(&self, t: &Thread, work: &Work, no_folder: bool, cx: &App) -> Vec<Fact> {
        let ws = self.workspace.read(cx);
        let mut out = vec![];
        let stands = |mark: Mark, words: String| Fact::new(Sign::Stands(mark), words);
        // With the sub-agent that asks on the card, "Sub-agent needs you" adds nothing. One
        // further down (a sub-agent's own) isn't on it.
        let listed = work.workers.iter().any(|w| w.needs_you);
        let why = self
            .why
            .get(&t.id)
            .filter(|w| !(listed && matches!(w, Why::SubAgent)));
        let resting = t.run_state == RunState::Idle;
        let waiting = resting && self.graph.waiting.contains(&t.id);
        // Cut off by a quit: in the words its row in the Inbox has.
        let cut_off =
            (ws.interrupted_offer(&t.id)).and_then(|o| match (&o.state, o.turn.waiting) {
                (ResumeState::Offered, false) => Some((Mark::NeedsYou, t!("sidebar-interrupted"))),
                (ResumeState::Offered, true) => {
                    Some((Mark::NeedsYou, t!("sidebar-waiting-for-you")))
                }
                (ResumeState::Resuming, _) => Some((Mark::Working, t!("sidebar-resuming"))),
                (ResumeState::Failed(_), _) => Some((Mark::Failed, t!("sidebar-not-resumed"))),
                (ResumeState::Going, _) => None,
            });
        // Read by nobody yet, and nothing above says so: a machine's thread, say.
        let unread = resting
            && t.is_unseen()
            && t.settled_at.is_none()
            && !waiting
            && why.is_none()
            && cut_off.is_none();
        if let Some((mark, words)) = cut_off {
            out.push(stands(mark, words));
        } else if let Some(why) = why {
            out.push(stands(Self::why_mark(why), why.shown()));
        } else if t.run_state == RunState::Working {
            out.push(match self.at_it_for(t, cx) {
                Some(d) => stands(
                    Mark::Working,
                    t!("row-working-for", time = crate::time::running(d)),
                ),
                None => stands(Mark::Working, t!("mark-working")),
            });
        } else if t.run_state == RunState::NeedsYou {
            // A machine out of reach: its thread as it last was, with nothing to say what for.
            out.push(stands(Mark::NeedsYou, t!("mark-needs-you")));
        } else if t.run_state == RunState::Failed {
            out.push(stands(Mark::Failed, t!("mark-failed")));
        } else if waiting && work.workers.is_empty() {
            out.push(stands(Mark::Working, t!("sidebar-waiting-on-sub-agents")));
        } else if let Some(p) = t.paused.as_ref().filter(|_| resting) {
            out.push(match p.resets_at {
                _ if p.offline => stands(Mark::Offline, trek_core::recover::OFFLINE_TITLE.into()),
                Some(at) => {
                    let time = crate::time::reset_clock(at, ws.now());
                    stands(
                        Mark::Paused,
                        t!("basecamp-paused-until", time = time.shown()),
                    )
                }
                None => stands(Mark::Paused, t!("sidebar-paused")),
            });
        }
        if unread {
            out.push(stands(Mark::Unread, t!("mark-unread")));
        }
        if ws.left_unsent(&t.id) {
            out.push(Fact::new(Sign::Unsent, t!("row-unsent")));
        }
        if let Some((number, state)) = ws.pr_checks.open_pr(&t.id) {
            let words = match number {
                Some(n) => t!("row-pull-request-number", number = format!("#{n}")),
                None => t!("row-pull-request"),
            };
            out.push(Fact::new(Sign::PullRequest, words).note(state.shown()));
        }
        if let Some(wt) = &t.worktree {
            let name = wt
                .branch
                .trim_start_matches(trek_core::worktree::BRANCH_PREFIX);
            out.push(if no_folder {
                stands(Mark::NoFolder, t!("composer-worktree-missing")).note(name)
            } else {
                Fact::new(Sign::Branch, name).note(t!("row-branch-from", base = &wt.base))
            });
        }
        let computer = match crate::machines::split_id(&t.id) {
            Some((host, _)) => ws.machines.get(host).map(|m| m.entry.name.as_str()),
            None => ws.carried_to(&t.id),
        };
        if let Some(name) = computer {
            out.push(Fact::new(
                Sign::Computer,
                t!("row-on-computer", machine = name),
            ));
        }
        if t.pinned_at.is_some() {
            out.push(stands(Mark::Pinned, t!("mark-pinned")));
        }
        if let Some(at) = t.snoozed_until.filter(|at| *at > ws.now()) {
            out.push(stands(Mark::Snoozed, crate::workspace::snoozed_until(at)));
        }
        if look::is_study(t, &self.study_dir) {
            out.push(stands(Mark::Study, t!("mark-study")));
        }
        out
    }

    /// Give `row` (thread `id`'s) its card: opened by the pointer resting on it, or by the right
    /// arrow key, and heard by a screen reader with the row.
    pub(super) fn with_card<E: StatefulInteractiveElement + ParentElement>(
        &self,
        row: E,
        id: &str,
        card: &Card,
        cx: &mut Context<Self>,
    ) -> E {
        let rows = self.peek.rows.clone();
        let (hovered, pressed, drawn) = (id.to_string(), id.to_string(), id.to_string());
        row.aria_tooltip(card.spoken())
            .on_hover(cx.listener(move |this, on: &bool, _, cx| this.peek_row(&hovered, *on, cx)))
            // A press opens the thread, drags it or asks for its menu: the card is in the way.
            .on_any_mouse_down(cx.listener(|this, _, _, cx| this.close_card(cx)))
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "right" && !event.keystroke.modifiers.modified() {
                    cx.stop_propagation();
                    this.enter_card(&pressed, window, cx);
                }
            }))
            .child(
                canvas(
                    move |bounds, _, _| {
                        rows.borrow_mut().insert(drawn, bounds);
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .top_0()
                .left_0()
                .size_full(),
            )
    }

    /// The pointer came onto the row of thread `id`, or left it.
    fn peek_row(&mut self, id: &str, on: bool, cx: &mut Context<Self>) {
        if on {
            self.peek.row = Some(id.to_string());
            if self.peek.open.as_deref() == Some(id) {
                self.peek.due = None;
                return;
            }
            // From one row to the next, its card takes over from the one that's up.
            let delay = match self.peek.open {
                Some(_) => CLOSE_DELAY,
                None => OPEN_DELAY,
            };
            let id = id.to_string();
            self.peek.due = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(delay).await;
                let _ = this.update(cx, |this, cx| {
                    if this.peek.row.as_ref() == Some(&id) {
                        this.peek.keys = None;
                        this.peek.open = Some(id);
                        cx.notify();
                    }
                });
            }));
        } else if self.peek.row.as_deref() == Some(id) {
            self.peek.row = None;
            self.close_card_soon(cx);
        }
    }

    /// The pointer came onto the card, or left it.
    fn peek_inside(&mut self, on: bool, cx: &mut Context<Self>) {
        self.peek.inside = on;
        if on {
            self.peek.due = None;
            self.pointer_moved(cx);
        } else {
            self.close_card_soon(cx);
            // Rows held for it.
            cx.notify();
        }
    }

    /// Close the card unless the pointer reaches it, or its row, in time. One the keys are in
    /// stays.
    fn close_card_soon(&mut self, cx: &mut Context<Self>) {
        self.peek.due = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(CLOSE_DELAY).await;
            let _ = this.update(cx, |this, cx| {
                let p = &this.peek;
                if p.keys.is_none() && !p.inside && p.row != p.open {
                    this.close_card(cx);
                }
            });
        }));
    }

    pub(super) fn close_card(&mut self, cx: &mut Context<Self>) {
        self.peek.due = None;
        self.peek.inside = false;
        self.peek.keys = None;
        if self.peek.open.take().is_some() {
            cx.notify();
        }
    }

    /// Open thread `id`'s card with the keys on its first entry.
    fn enter_card(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.peek.due = None;
        self.peek.keys = Some(window.focused(cx));
        self.peek.open = Some(id.to_string());
        // With no entry to stand on (background work alone) the card itself has the keys.
        let first = self.thread_of_card(cx).and_then(|t| {
            let card = self.thread_card(&t, self.at_work(&t, cx), look::no_folder(&t), cx);
            card.workers().next().map(|w| w.key().to_string())
        });
        match first {
            Some(key) => self.entry(&key, cx).focus(window, cx),
            None => self.peek.focus.focus(window, cx),
        }
        self.peek.keys_at = 0;
        cx.notify();
    }

    /// Close the card and give the keys back to the row they came from.
    fn leave_card(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(back) = self.peek.keys.take().flatten() {
            back.focus(window, cx);
        }
        self.close_card(cx);
    }

    fn entry(&mut self, key: &str, cx: &mut Context<Self>) -> FocusHandle {
        self.peek
            .entries
            .entry(key.to_string())
            .or_insert_with(|| cx.focus_handle().tab_stop(true))
            .clone()
    }

    fn thread_of_card(&self, cx: &App) -> Option<Thread> {
        let id = self.peek.open.as_ref()?;
        self.workspace.read(cx).thread(id).cloned()
    }

    /// Up, Down, Left and Escape in the card (Enter presses the entry they're on).
    fn card_key(
        &mut self,
        shown: &[FocusHandle],
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let step: isize = match event.keystroke.key.as_str() {
            "left" | "escape" => {
                cx.stop_propagation();
                return self.leave_card(window, cx);
            }
            "down" => 1,
            "up" => -1,
            _ => return,
        };
        cx.stop_propagation();
        if let Some(at) = shown.iter().position(|h| h.is_focused(window)) {
            let to = at.saturating_add_signed(step).min(shown.len() - 1);
            shown[to].focus(window, cx);
        }
    }

    /// Go to a sub-agent, as the thread's own list does: one Trek runs opens its thread, the
    /// agent's own its row in this one.
    fn go_to_worker(&mut self, parent: &str, worker: &Worker, cx: &mut Context<Self>) {
        self.close_card(cx);
        let own = worker
            .child
            .clone()
            .filter(|c| self.workspace.read(cx).thread(c).is_some());
        match own {
            Some(child) => self.open(child, None, cx),
            None => {
                self.open(parent.to_string(), None, cx);
                self.workspace
                    .update(cx, |ws, cx| ws.reveal_sub_agent(parent, &worker.row, cx));
            }
        }
    }

    /// The open card, beside its row. It goes when its row is off the list, or when the keys have
    /// moved on.
    pub(super) fn open_card(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        // Where the rows are now is noted again as they're drawn.
        let at = std::mem::take(&mut *self.peek.rows.borrow_mut());
        let id = self.peek.open.clone()?;
        let keys_gone = self.peek.keys.is_some()
            && !self.peek.focus.is_focused(window)
            && !self.peek.entries.values().any(|h| h.is_focused(window));
        let card = self.thread_of_card(cx).filter(|_| !keys_gone).map(|t| {
            let (finished, failed) = self.workspace.read(cx).sub_agents_ended(&t.id);
            let card = self.thread_card(&t, self.at_work(&t, cx), look::no_folder(&t), cx);
            card.with_ended(finished, failed)
        });
        let (Some(card), Some(row)) = (card, at.get(&id).copied()) else {
            // Its row has gone with the keys still in it: back to where they came from.
            match keys_gone {
                true => self.close_card(cx),
                false => self.leave_card(window, cx),
            }
            return None;
        };
        let keys: Vec<String> = card.workers().map(|w| w.key().to_string()).collect();
        if self.peek.keys.is_some() {
            let on = (self.peek.entries.iter())
                .find(|(_, h)| h.is_focused(window))
                .map(|(key, _)| key.clone());
            match on.map(|on| keys.iter().position(|k| *k == on)) {
                Some(Some(at)) => self.peek.keys_at = at,
                // The one they were on is done: to the one in its place, or the last.
                Some(None) => match keys.get(self.peek.keys_at).or(keys.last()) {
                    Some(key) => self.entry(key, cx).focus(window, cx),
                    None => self.peek.focus.focus(window, cx),
                },
                None => {}
            }
        }
        let entries: Vec<FocusHandle> = keys.iter().map(|key| self.entry(key, cx)).collect();
        self.peek.entries.retain(|key, _| keys.contains(key));
        let body = render(&id, &card, &entries, window.viewport_size().height, cx)
            .test_support()
            .track_focus(&self.peek.focus)
            .on_hover(cx.listener(|this, on: &bool, _, cx| this.peek_inside(*on, cx)))
            .on_mouse_move(cx.listener(|this, _, _, cx| this.pointer_moved(cx)))
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                this.card_key(&entries, event, window, cx)
            }))
            .with_animation(
                SharedString::from(format!("workers-card-in-{id}")),
                crate::motion::timed(crate::motion::FADE),
                |el, t| el.opacity(t),
            );
        Some(
            deferred(
                Positioner::side(row)
                    .placement(Placement::Right)
                    .align(Align::Start)
                    .offset(px(GAP))
                    .margin(px(8.))
                    .occlude()
                    .child(body),
            )
            .with_priority(POPUP_PRIORITY)
            .into_any_element(),
        )
    }

    /// The thread whose card is open.
    #[cfg(any(test, feature = "test-support"))]
    pub fn card_open(&self) -> Option<&str> {
        self.peek.open.as_deref()
    }

    /// What `t`'s card says, as a screen reader hears it with the row.
    #[cfg(any(test, feature = "test-support"))]
    pub fn card_says(&self, t: &Thread, cx: &App) -> String {
        self.thread_card(t, self.at_work(t, cx), look::no_folder(t), cx)
            .spoken()
            .to_string()
    }
}

/// A line of the card: the row's own icon, what it says, and what goes with it, quieter.
fn fact(ix: usize, fact: &Fact, cx: &App) -> AnyElement {
    let muted = cx.theme().muted_foreground;
    let small = |icon: crate::assets::Lucide| {
        Some(
            Icon::new(icon)
                .size(px(13.))
                .text_color(muted)
                .into_any_element(),
        )
    };
    let sign = match fact.sign {
        Sign::Stands(mark) => look::glyph(mark, cx),
        Sign::PullRequest => small(crate::assets::Lucide::GitPullRequest),
        Sign::Branch => small(crate::assets::Lucide::GitBranch),
        Sign::Computer => small(crate::assets::Lucide::Laptop),
        Sign::Unsent => small(crate::assets::Lucide::Pencil),
    };
    h_flex()
        .id(("card-fact", ix))
        .test_support()
        .items_start()
        .gap(px(8.))
        .px(px(8.))
        .py(px(2.))
        .line_height(px(20.))
        .child(
            h_flex()
                .flex_none()
                .w(px(14.))
                .h(px(20.))
                .justify_center()
                .children(sign),
        )
        .child(
            div()
                .min_w_0()
                .line_clamp(4)
                .text_ellipsis()
                .child(fact.words.clone()),
        )
        .children(fact.note.as_ref().map(|note| {
            div()
                .flex_none()
                .max_w(relative(0.5))
                .truncate()
                .text_size(px(text::LABEL))
                .text_color(muted)
                .child(note.clone())
        }))
        .into_any_element()
}

fn render(
    id: &str,
    card: &Card,
    entries: &[FocusHandle],
    window_height: Pixels,
    cx: &mut Context<Sidebar>,
) -> Stateful<Div> {
    let theme = cx.theme().clone();
    let muted = theme.muted_foreground;
    let mut entries = entries.iter();
    let time = |d: Duration| {
        div()
            .flex_none()
            .text_size(px(text::LABEL))
            .text_color(muted)
            .child(briefly(d))
    };
    let rule = || {
        div()
            .h(px(1.))
            .mx(px(8.))
            .my(px(4.))
            .bg(theme.foreground.opacity(0.08))
    };
    let heading = || {
        h_flex()
            .h(px(24.))
            .px(px(8.))
            .text_size(px(text::LABEL))
            .font_medium()
    };
    let mut ix = 0usize;
    let mut groups = vec![];
    for (g, group) in card.groups.iter().enumerate() {
        let label = heading()
            .id(SharedString::from(if group.needs_you {
                "workers-card-needs"
            } else {
                "workers-card-working"
            }))
            .test_support()
            .when(g > 0, |el| el.mt(px(4.)))
            .text_color(if group.needs_you {
                palette::needs_you_text(cx)
            } else {
                muted
            })
            .child(group.label.clone());
        let mut rows = v_flex().child(label);
        for worker in &group.workers {
            let (parent, to) = (id.to_string(), worker.clone());
            let el = h_flex()
                .id(("workers-card-entry", ix))
                .role(Role::Button)
                .aria_label(worker.spoken())
                .keyboard_reachable(cx)
                .test_support()
                .items_start()
                .gap(px(8.))
                .px(px(8.))
                .py(px(4.))
                .rounded(px(fluent::control(radius::CONTROL)))
                .cursor_pointer()
                .hover(|s| s.bg(theme.foreground.opacity(0.06)))
                .active(|s| s.bg(theme.foreground.opacity(0.1)))
                .child(h_flex().flex_none().h(px(18.)).child(ui::agent_logo(
                    &worker.agent,
                    px(14.),
                    cx,
                )))
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .line_height(px(18.))
                        // A long name has two lines; past that, its thread has it whole.
                        .child(
                            div()
                                .line_clamp(2)
                                .text_ellipsis()
                                .child(worker.name.clone()),
                        )
                        // What it asks; on another machine only that it does is known.
                        .when(worker.needs_you, |el| {
                            let asks = worker.asks.clone();
                            el.child(
                                div()
                                    .truncate()
                                    .text_size(px(text::LABEL))
                                    .text_color(muted)
                                    .child(
                                        asks.unwrap_or_else(|| t!("workers-open-to-answer").into()),
                                    ),
                            )
                        }),
                )
                // How long it has waited isn't known: the time is for what's working.
                .when(!worker.needs_you, |el| {
                    el.child(time(worker.elapsed).line_height(px(18.)))
                })
                .on_click(cx.listener(move |this, _, _, cx| this.go_to_worker(&parent, &to, cx)))
                .when_some(entries.next(), |el, handle| el.track_focus(handle));
            rows = rows.child(el);
            ix += 1;
        }
        // Under the names, not the logos.
        rows = rows.children(group.more.as_ref().map(|more| {
            div()
                .pl(px(30.)) // scale: ok, under the words, past the mark
                .py(px(4.))
                .text_size(px(text::LABEL))
                .text_color(muted)
                .child(more.clone())
        }));
        groups.push(rows);
    }
    ui::menu_surface(cx)
        .id("workers-card")
        .role(Role::Group)
        .aria_label(t!("workers-label"))
        .w(px(WIDTH))
        .max_h(window_height - px(16.))
        .overflow_y_scroll()
        .p(px(6.))
        .text_size(px(look::TITLE_SIZE))
        .text_color(theme.popover_foreground)
        .child(
            div()
                .id("card-title")
                .test_support()
                .px(px(8.))
                .py(px(4.))
                .line_height(px(18.))
                .line_clamp(3)
                .text_ellipsis()
                .font_medium()
                .child(card.title.clone()),
        )
        .children(card.facts.iter().enumerate().map(|(i, f)| fact(i, f, cx)))
        .when(!card.groups.is_empty(), |el| el.child(rule()))
        .children(groups)
        .when(card.failed.is_some() || card.finished.is_some(), |el| {
            el.child(
                h_flex()
                    .id("workers-card-ended")
                    .test_support()
                    .gap(px(8.))
                    .pl(px(30.)) // scale: ok, under the words, past the mark
                    .py(px(4.))
                    .text_size(px(text::LABEL))
                    .text_color(muted)
                    .children(
                        (card.failed.clone())
                            .map(|n| div().text_color(palette::failed(cx)).child(n)),
                    )
                    .children(card.finished.clone()),
            )
        })
        .children(card.background.as_ref().map(|words| {
            v_flex()
                .child(rule())
                .child(heading().text_color(muted).child(t!("workers-background")))
                .child(
                    h_flex()
                        .id("workers-card-background")
                        .test_support()
                        .items_start()
                        .gap(px(8.))
                        .px(px(8.))
                        .py(px(4.))
                        .line_height(px(18.))
                        .child(
                            h_flex().flex_none().h(px(18.)).child(
                                Icon::new(crate::assets::Lucide::Activity)
                                    .size(px(14.))
                                    .text_color(muted),
                            ),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .line_clamp(3)
                                .text_ellipsis()
                                .child(words.clone()),
                        )
                        .children(card.background_for.map(|d| time(d).line_height(px(18.)))),
                )
        }))
        .child(rule())
        .child(
            h_flex()
                .px(px(8.))
                .py(px(4.))
                .gap(px(8.))
                .text_size(px(text::LABEL))
                .text_color(muted)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .child(t!("workers-runs-on", what = &card.runs)),
                )
                .children(card.when.as_ref().map(|when| {
                    div()
                        .id("card-when")
                        .test_support()
                        .flex_none()
                        .child(when.clone())
                })),
        )
}

#[cfg(test)]
mod tests {
    // By name: GPUI's prelude has a `test` attribute of its own.
    use super::{
        AtWork, Card, Fact, Job, Lasts, Mark, Sign, Work, Worker, background_words, briefly, lasts,
    };
    use std::time::Duration;
    use trek_agents::BackgroundKind;
    use trek_core::AgentId;

    #[test]
    fn what_ends_by_itself_is_told_from_what_runs_for_good() {
        let shell = |line: &str| lasts("", Some(line), BackgroundKind::Shell, false);
        for line in [
            "cargo build --release",
            "cd app && npm test",
            "npm run build:web",
            "gh run watch 123 --exit-status",
            "gh pr checks 12 --watch",
            "xcodebuild test -scheme App | tail -5",
            "cd server && npm test",
            "cd dev && make",
            "cargo test -p server",
            "npm run build:dev",
            // Words it's given, not what it does.
            "cargo test watch",
            "cargo test -p app -- watch",
            "rg 'while true' src; cargo build --release",
            "cargo build # while true",
            "while true; do cargo test && break; done",
            "while true; do cargo test || { break; }; done",
            r#"bash -c "while true; do gh run view 1 | grep -q \"status: completed\" && break; sleep 30; done""#,
        ] {
            assert_eq!(shell(line), Lasts::UntilDone, "{line}");
        }
        for line in [
            "npm run dev",
            "npm run build && npm start",
            "cargo watch -x build",
            "vite build --watch",
            "npm run test:watch",
            "make watch",
            "npx webpack serve",
            "tail -f build.log",
            "tail -n0 -F build.log",
            "tail --follow=name build.log",
            "docker compose up",
            "docker compose logs -f web",
            "python3 -m http.server 8000",
            "python manage.py runserver",
            "hugo serve",
            "while true; do date; sleep 5; done",
            "while true; do cargo test; echo 'no exit'; done",
            "nohup bash -c 'while :; do cargo build; done'",
            "bash -l -c 'while true; do date; done'",
            "bash -euo pipefail -c 'while true; do date; done'",
            "{ while true; do date; sleep 5; done; } > log",
            "npx vitest watch",
        ] {
            assert_eq!(shell(line), Lasts::ForGood, "{line}");
        }
        for line in [
            "./deploy.sh",
            "docker compose up -d",
            "tail -5 build.log",
            "kubectl logs --follow=false web",
            "sleep 600",
            "cd server && ./deploy.sh",
            "cargo run -p server --bin seed",
        ] {
            assert_eq!(shell(line), Lasts::Unknown, "{line}");
        }
        // One of the user's own that says where it's served, and what an agent keeps an eye on.
        let said = super::says_where_its_served("ready on http://localhost:4000/");
        assert!(said);
        let start = Some("./start.sh");
        assert_eq!(
            lasts("Start it", start, BackgroundKind::Shell, said),
            Lasts::ForGood
        );
        assert_eq!(
            lasts("Errors", start, BackgroundKind::Monitor, false),
            Lasts::ForGood
        );
        let ci = Some("gh run watch 123");
        assert_eq!(
            lasts("CI", ci, BackgroundKind::Monitor, false),
            Lasts::UntilDone
        );
        // Kept an eye on, a test run still ends; one that starts over still doesn't.
        for (line, how) in [
            ("cargo test", Lasts::UntilDone),
            ("npx vitest --watch", Lasts::ForGood),
        ] {
            let monitor = lasts("Tests", Some(line), BackgroundKind::Monitor, false);
            assert_eq!(monitor, how, "{line}");
        }
        // The call isn't known: its title is all there is (Codex names it by its command).
        assert_eq!(
            lasts("cargo test", None, BackgroundKind::Shell, false),
            Lasts::UntilDone
        );
    }

    fn worker(name: &str, mins: u64) -> Worker {
        Worker {
            row: name.into(),
            child: None,
            agent: AgentId::Codex,
            model: Some("Sol".into()),
            name: name.into(),
            needs_you: false,
            asks: None,
            elapsed: Duration::from_secs(mins * 60 + 5),
        }
    }

    fn asking(name: &str, mins: u64) -> Worker {
        Worker {
            needs_you: true,
            asks: Some("Run cargo test?".into()),
            ..worker(name, mins)
        }
    }

    fn job(title: &str) -> Job {
        Job {
            title: title.into(),
            kind: BackgroundKind::Shell,
            elapsed: Some(Duration::from_secs(3_900)),
        }
    }

    fn card(workers: Vec<Worker>, jobs: Vec<Job>) -> Card {
        Card::new(
            "Fix the login".into(),
            vec![],
            "Claude Code · Opus 5.5".into(),
            Work { workers, jobs },
        )
    }

    /// Each group as it reads: its label, its names with their times, and what's left out.
    fn lines(card: &Card) -> Vec<String> {
        card.groups
            .iter()
            .flat_map(|g| {
                [g.label.clone()]
                    .into_iter()
                    .chain(g.workers.iter().map(|w| match w.needs_you {
                        true => w.name.clone(),
                        false => format!("{} {}", w.name, briefly(w.elapsed)),
                    }))
                    .chain(g.more.clone())
            })
            .collect()
    }

    fn words(titles: &[&str]) -> String {
        let jobs: Vec<Job> = titles.iter().map(|t| job(t)).collect();
        background_words(&jobs).expect("words")
    }

    #[test]
    fn a_quiet_thread_says_its_branch_and_who_runs_it() {
        let branch = Fact::new(Sign::Branch, "login-fix").note("from main");
        let card = Card::new(
            "Fix the login".into(),
            vec![branch],
            "Codex".into(),
            Work::default(),
        );
        assert_eq!(card.groups, []);
        assert_eq!(card.background, None);
        assert_eq!(card.spoken(), "login-fix, from main. Codex");
    }

    #[test]
    fn one_worker_is_named_with_how_long_it_has_worked() {
        let card = card(vec![worker("Review the cache", 4)], vec![]);
        assert_eq!(lines(&card), ["1 sub-agent working", "Review the cache 4m"]);
        assert_eq!(card.background, None);
        assert_eq!(
            card.spoken(),
            "1 sub-agent working: Review the cache. Claude Code · Opus 5.5"
        );
    }

    #[test]
    fn what_needs_you_comes_first_then_the_longest_at_work() {
        let card = card(
            vec![
                worker("New", 0),
                worker("Old", 75),
                asking("Asks", 2),
                worker("Middle", 9),
            ],
            vec![],
        );
        assert_eq!(
            lines(&card),
            [
                "1 sub-agent needs you",
                "Asks",
                "3 working",
                "Old 1h 15m",
                "Middle 9m",
                "New <1m"
            ]
        );
        assert!(
            card.spoken()
                .starts_with("1 sub-agent needs you: Asks. 3 working: Old, Middle, New")
        );
    }

    #[test]
    fn twenty_workers_are_six_names_and_a_count() {
        let many = |n: u64| (0..n).map(|i| worker(&format!("w{i}"), 30 - i)).collect();
        let twenty = card(many(20), vec![]);
        let read = lines(&twenty);
        assert_eq!(read.len(), 8);
        assert_eq!(read[0], "20 sub-agents working");
        assert_eq!(read[1], "w0 30m");
        assert_eq!(read[7], "14 more");
        // One over: its name, not "1 more".
        let seven = card(many(7), vec![]);
        assert_eq!(seven.workers().count(), 7);
        assert_eq!(seven.groups[0].more, None);
    }

    #[test]
    fn many_asking_leave_the_rest_as_a_count() {
        let mut all: Vec<Worker> = (0..9).map(|i| asking(&format!("a{i}"), 30 - i)).collect();
        all.extend((0..5).map(|i| worker(&format!("w{i}"), 9 - i)));
        let card = card(all, vec![]);
        let read = lines(&card);
        assert_eq!(read[0], "9 sub-agents need you");
        assert_eq!(read[7..], ["3 more", "5 working"]);
    }

    #[test]
    fn what_ended_is_a_count_while_others_work_and_nothing_after() {
        let some = card(vec![worker("Review the cache", 4)], vec![]).with_ended(2, 1);
        assert_eq!(some.failed.as_deref(), Some("1 failed"));
        assert_eq!(some.finished.as_deref(), Some("2 finished"));
        let none = card(vec![worker("Review the cache", 4)], vec![]).with_ended(0, 0);
        assert_eq!((none.failed, none.finished), (None, None));
        let after = card(vec![], vec![job("npm run dev")]).with_ended(2, 1);
        assert_eq!((after.failed, after.finished), (None, None));
    }

    #[test]
    fn background_work_left_after_the_turn_stands_alone() {
        let one = card(vec![], vec![job("npm run dev")]);
        assert_eq!(one.groups, []);
        assert_eq!(one.background.as_deref(), Some("Dev server"));
        assert_eq!(one.background_for.map(briefly).as_deref(), Some("1h 5m"));
        assert_eq!(
            one.spoken(),
            "In the background: Dev server. Claude Code · Opus 5.5"
        );
        // Several have no one time.
        let two = card(vec![], vec![job("npm run dev"), job("cargo build")]);
        assert_eq!(two.background_for, None);
    }

    #[test]
    fn a_thread_that_asks_itself_says_why_first() {
        let work = Work {
            workers: vec![worker("Review the cache", 4)],
            jobs: vec![],
        };
        let why = Fact::new(Sign::Stands(Mark::NeedsYou), "Waiting: run cargo test?");
        let card = Card::new("Fix the login".into(), vec![why], "Codex".into(), work);
        assert!(
            card.spoken()
                .starts_with("Waiting: run cargo test?. 1 sub-agent working")
        );
    }

    #[test]
    fn commands_are_said_in_words() {
        for (command, said) in [
            (
                "cd ~/app && PORT=5173 npm run dev -- --host 2>&1 | tee /tmp/dev.log",
                "Dev server",
            ),
            ("python3 -m http.server 8000", "Dev server"),
            (
                "until gh pr checks 412 --watch; do sleep 30; done",
                "CI checks",
            ),
            ("gh run watch 99", "CI checks"),
            (
                "lockf -k /tmp/l cargo test --workspace > /tmp/t.txt 2>&1",
                "Test run",
            ),
            ("cargo watch -x test", "Test watcher"),
            ("./node_modules/.bin/vitest --watch", "Test watcher"),
            ("xcodebuild -scheme App build", "Build"),
            ("pnpm build:web", "Build"),
            ("tail -f /tmp/server.log", "Log"),
            ("sleep 600", "Timer"),
            (
                "for i in $(seq 1 9); do curl -s localhost; sleep 5; done",
                "1 command",
            ),
            ("./scripts/sync.sh --all", "1 command"),
            ("make-believe --now", "1 command"),
            // Programs count where they run, not where they're mentioned.
            ("grep -rn jest src", "1 command"),
            ("git commit -m \"make it faster\"", "1 command"),
            ("sleep 5 && ./deploy.sh", "1 command"),
            ("zsh -lc 'cd ~/app && npm run dev'", "Dev server"),
            ("nice -n 10 timeout 90 cargo build --release", "Build"),
            ("nohup sh -c 'npm run dev'", "Dev server"),
            ("timeout 90s sh -c 'cargo test'", "Test run"),
            ("make", "Build"),
            ("make dev", "Dev server"),
            ("./gradlew test", "Test run"),
            // The agent's own words for it.
            ("Wait for the release build", "Wait for the release build"),
        ] {
            assert_eq!(words(&[command]), said, "{command}");
        }
    }

    #[test]
    fn background_work_is_grouped_by_kind_with_plain_commands_last() {
        assert_eq!(
            words(&[
                "./a.sh -x",
                "npm run dev",
                "./b.sh -x",
                "cargo test",
                "pytest -q"
            ]),
            "Dev server, 2 test runs and 2 commands"
        );
        // Past three kinds, two and a count, its number and "more" held together.
        let five = [
            "npm run dev",
            "cargo test",
            "make",
            "tail -f x",
            "./a.sh -x",
            "./b.sh -x",
        ];
        assert_eq!(words(&five[..3]), "Dev server, test run and build");
        assert_eq!(words(&five), "Dev server, test run and 4\u{a0}more");
    }

    #[test]
    fn no_command_line_or_path_ever_shows() {
        for raw in [
            "FOO=1 ./run.sh > /tmp/out",
            "Rscript -e 'x <- 1'",
            "Rscript analysis.R",
            "R CMD BATCH run.R",
            "a_single_word",
            "",
            "Users/me/a b",
        ] {
            assert_eq!(words(&[raw]), "1 command", "{raw}");
        }
        let watched = Job {
            kind: BackgroundKind::Monitor,
            ..job("grep --line-buffered ERROR /var/log/app.log")
        };
        assert_eq!(background_words(&[watched]).as_deref(), Some("Watcher"));
        let named = Job {
            kind: BackgroundKind::Monitor,
            ..job("errors in the server log")
        };
        assert_eq!(
            background_words(&[named]).as_deref(),
            Some("Errors in the server log")
        );
    }

    #[test]
    fn a_name_is_one_plain_line_without_its_model() {
        let at = |name: &str, model: Option<&str>| {
            let a = AtWork {
                row: "r".into(),
                agent: AgentId::Codex,
                name: name.into(),
                model: model.map(Into::into),
                child: None,
                started: std::time::Instant::now(),
                elapsed: Duration::ZERO,
                background: false,
                needs_you: false,
            };
            Worker::new(a, None).name
        };
        assert_eq!(at("Sol: Review the cache", Some("Sol")), "Review the cache");
        assert_eq!(at("Sol: Review the cache", None), "Sol: Review the cache");
        assert_eq!(
            at("\n  Check   the pages.\n\n1. All", None),
            "Check the pages."
        );
        assert_eq!(at("", None), "Sub-agent");
    }

    #[test]
    fn a_screen_reader_hears_who_works_on_what_and_for_how_long() {
        assert_eq!(
            worker("Review the cache", 61).spoken(),
            "Review the cache, Sol on Codex, working for 1 hour 1 minute"
        );
        assert_eq!(
            asking("Review the cache", 1).spoken(),
            "Review the cache, Sol on Codex, needs you: Run cargo test?"
        );
    }

    #[test]
    fn whole_hours_have_no_minutes() {
        let at = |mins: u64| briefly(Duration::from_secs(mins * 60));
        assert_eq!(
            [at(59), at(60), at(61), at(120)],
            ["59m", "1h", "1h 1m", "2h"]
        );
    }
}
