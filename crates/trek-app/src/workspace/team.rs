//! A job several agents work on, as one team: who is on it and how each stands, for the bar above
//! its lead's composer and the Team tool (`panels::team`), and the board they share (`board`).
//!
//! A job is its lead, the thread the user wrote in, and every thread and sub-agent under it,
//! however deep. It begins as the lead's first worker starts, and a new one begins once the user
//! has written there again and nobody is at work any more.

mod board;

use super::{TaskState, ThreadState, Workspace};
use crate::activity::ToolKind;
use board::Board;
use gpui_kit::Context;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;
use trek_core::AgentId;
use trek_core::store::{Item, Thread, ToolStatus};
use trek_core::team::{self, Post, Steps};

/// How far up from a worker its lead is looked for.
const LEVELS: usize = 32;
/// The most workers a job gives two lines each, and a square for each step. With more it's a line
/// and a square each, and those that are done fold into one line.
pub const FEW: usize = 6;
/// The most steps its bar draws: past that, a square stands for an agent.
const STEPS: usize = 30;
/// The most logos it wears.
const LOGOS: usize = 4;
/// The most agents it draws.
const DRAWN: usize = 60;
/// The most characters kept of what one agent told another: a line of it shows.
const WORDS: usize = 600;

/// The jobs under way, by lead.
#[derive(Default)]
pub(super) struct Teams {
    jobs: HashMap<String, Job>,
    /// Who started each thread that started others: known still once it's archived and out of
    /// the lists, so that those it started stay on the job.
    ups: HashMap<String, String>,
}

#[derive(Default)]
struct Job {
    /// When it began (unix ms).
    since: i64,
    /// The user stopped them all: one still starting on another computer stops as it comes.
    stopped: bool,
    /// What each was last told by another on the job (`send_to_thread`).
    told: HashMap<String, Words>,
    board: Board,
}

/// How an agent on a job stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Stands {
    NeedsYou,
    Working,
    Paused,
    Failed,
    Stopped,
    Finished,
}

impl Stands {
    /// At work, or on its way back to it.
    pub fn live(self) -> bool {
        matches!(self, Stands::NeedsYou | Stands::Working | Stands::Paused)
    }
}

/// An agent on a job, as the Team tool shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct Member {
    pub id: String,
    pub title: String,
    pub agent: AgentId,
    pub stands: Stands,
    pub lead: bool,
    /// What it does: its own word for it, where it has one, else the step it's on.
    pub doing: Option<String>,
    /// What kind of step that is.
    pub kind: Option<ToolKind>,
    /// Its own to-do list, where it keeps one.
    pub steps: Option<Steps>,
    /// What was last said between it and another on the job.
    pub said: Option<Words>,
    /// The first line of its answer, once it's done.
    pub answer: Option<String>,
    /// An agent's own sub-agent: `id` is the thread it works in, and this its row there.
    pub row: Option<String>,
    /// The files it said it changes.
    pub changing: Vec<String>,
    /// Those of them others at work change too, and the titles of those others.
    pub shared: Vec<String>,
    pub with: Vec<String>,
    /// How long it has been at it, while it is.
    pub elapsed: Option<Duration>,
}

/// What one on a job said to another: a question or news for it on the board, or a message.
#[derive(Debug, Clone, PartialEq)]
pub struct Words {
    at: i64,
    /// The threads of who said it, and of who it's for (`None`: everyone).
    pub from: String,
    pub to: Option<String>,
    pub asks: bool,
    /// Its first line.
    pub text: String,
}

/// A job, for the Team tool.
#[derive(Debug, Clone, PartialEq)]
pub struct Team {
    pub lead: String,
    /// The lead first, then those that need the user, those at work and those that are done.
    pub members: Vec<Member>,
    /// Oldest first.
    pub posts: Arc<Vec<Post>>,
    /// When the job began (unix ms), if Trek keeps one.
    pub since: Option<i64>,
}

/// Who else is on a thread's job, for the hub.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Others {
    pub ids: Vec<String>,
    pub waiting: usize,
    pub working: usize,
}

/// A job at a glance, for the bar above its lead's composer.
#[derive(Debug, Clone, PartialEq)]
pub struct Glance {
    /// Whose logos it wears: each kind of agent at it once.
    pub logos: Vec<AgentId>,
    pub squares: Squares,
    /// How many of them are done, of how many: steps when each agent keeps a to-do list and they
    /// fit, agents otherwise.
    pub done: usize,
    pub all: usize,
    pub steps: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Squares {
    /// A square a step, by worker, and how it stands. `None`: it keeps no list, and has none.
    Steps(Vec<(Stands, Option<Steps>)>),
    /// A square an agent.
    Agents(Vec<Stands>),
}

impl Team {
    /// Whether its workers are few enough to show one by one.
    pub fn few(&self) -> bool {
        self.members.len() <= FEW + 1
    }

    /// The one row to look at first: who needs the user, else whoever was told something last.
    pub fn focus(&self) -> Option<usize> {
        let workers = || self.members.iter().enumerate().skip(1);
        let asks = workers().find(|(_, m)| m.stands == Stands::NeedsYou);
        let told = || {
            workers()
                .filter_map(|(ix, m)| Some((ix, m, m.said.as_ref()?)))
                // What was said between two is with both: under the one it was for.
                .max_by_key(|(ix, m, w)| (w.at, w.to.as_ref() == Some(&m.id), usize::MAX - ix))
                .map(|(ix, ..)| ix)
        };
        asks.map(|(ix, _)| ix).or_else(told)
    }

    pub fn count(&self, is: impl Fn(Stands) -> bool) -> usize {
        self.members.iter().filter(|m| is(m.stands)).count()
    }
}

/// The first line of `text` that says something, without Markdown's marks around it: a rule and a
/// heading over it ("**Done**") don't, unless there's nothing else.
fn first_line(text: &str) -> String {
    let heads = |l: &&str| {
        let bold = l.strip_prefix("**").and_then(|l| l.strip_suffix("**"));
        l.starts_with('#') || bold.is_some_and(|b| !b.contains("**"))
    };
    let lines = || {
        (text.lines().map(str::trim)).filter(|l| {
            // Nor what a block of code is in.
            !l.starts_with("```") && l.chars().any(char::is_alphanumeric)
        })
    };
    let line = (lines().find(|l| !heads(l)).or_else(|| lines().next())).unwrap_or_default();
    let line = ["- ", "* ", "+ "]
        .iter()
        .find_map(|b| line.strip_prefix(b))
        .unwrap_or(line);
    line.trim_matches(['#', '*', '>', ' ', '\t'])
        .replace("**", "")
        .replace('`', "")
}

impl Workspace {
    /// The jobs there were as Trek last quit.
    pub(super) fn restore_teams(&mut self) {
        let jobs = self.store.team_jobs().unwrap_or_else(|e| {
            tracing::warn!("read the jobs run by several agents: {e:#}");
            vec![]
        });
        for (lead, since) in jobs {
            let posts = self.store.team_posts(&lead).unwrap_or_default();
            let job = Job {
                since,
                board: Board::kept(posts),
                ..Default::default()
            };
            self.teams.jobs.insert(lead, job);
        }
    }

    /// Who `t` works for: the thread that started it, or the one it goes on from. Past those
    /// archived since.
    fn up_of<'a>(&'a self, t: &'a Thread) -> Option<&'a str> {
        let up = [&t.parent_id, &t.started_by, &t.continued_from];
        let mut up = up.into_iter().flatten().next()?.as_str();
        for _ in 0..LEVELS {
            let gone = self.thread(up).is_none_or(|t| t.archived_at.is_some());
            match self.teams.ups.get(up).filter(|_| gone) {
                Some(next) => up = next,
                None => break,
            }
        }
        Some(up)
    }

    /// The thread at the top of the job `id` is on: itself, when nothing started it.
    pub fn team_lead(&self, id: &str) -> String {
        let mut at = id;
        for _ in 0..LEVELS {
            let up = self.thread(at).and_then(|t| self.up_of(t));
            // Archived, it leads no more.
            match up.filter(|up| self.thread(up).is_some_and(|t| t.archived_at.is_none())) {
                Some(up) => at = up,
                None => break,
            }
        }
        at.to_string()
    }

    /// Every thread under `lead`, however deep, here and on other computers.
    fn under(&self, lead: &str) -> Vec<&Thread> {
        let mut by: HashMap<&str, Vec<&Thread>> = HashMap::new();
        let all = (self.threads.iter()).chain(self.machines.list.iter().flat_map(|m| &m.threads));
        for t in all.filter(|t| t.side_of.is_none() && !t.for_board && t.archived_at.is_none()) {
            if let Some(up) = self.up_of(t) {
                by.entry(up).or_default().push(t);
            }
        }
        let (mut out, mut seen): (Vec<&Thread>, HashSet<&str>) = (vec![], HashSet::from([lead]));
        let mut next = vec![lead];
        while let Some(at) = next.pop() {
            for t in by.get(at).into_iter().flatten() {
                if seen.insert(&t.id) {
                    next.push(&t.id);
                    out.push(t);
                }
            }
        }
        out.sort_by_key(|t| t.created_at);
        out
    }

    /// When the user last wrote to `lead`'s agent: there, or in a thread it went on in.
    fn job_asked(&self, lead: &str) -> Option<i64> {
        let mut last = self.last_asked(lead);
        let mut line = HashSet::from([lead]);
        for t in self.under(lead) {
            let goes_on = t.parent_id.is_none()
                && t.started_by.is_none()
                && (t.continued_from.as_deref()).is_some_and(|from| line.contains(from));
            if goes_on {
                line.insert(&t.id);
                // Its first message is the brief it was handed.
                if self.prompts(&t.id) > 1 {
                    last = last.max(self.last_asked(&t.id));
                }
            }
        }
        last
    }

    fn stands(&self, t: &Thread) -> Stands {
        let stopped = self.stopped_by_user(&t.id);
        if t.parent_id.is_some() {
            return match self.task_state(&t.id) {
                TaskState::NeedsYou => Stands::NeedsYou,
                TaskState::Running if t.paused.is_some() => Stands::Paused,
                TaskState::Running => Stands::Working,
                TaskState::Done => Stands::Finished,
                TaskState::Failed => Stands::Failed,
                TaskState::Cancelled => Stands::Stopped,
            };
        }
        match self.thread_state(&t.id) {
            ThreadState::NeedsApproval => Stands::NeedsYou,
            ThreadState::Working => Stands::Working,
            ThreadState::Paused => Stands::Paused,
            ThreadState::Interrupted => Stands::Stopped,
            ThreadState::Finished | ThreadState::Failed if stopped => Stands::Stopped,
            ThreadState::Failed => Stands::Failed,
            ThreadState::Finished => Stands::Finished,
        }
    }

    /// The threads on `lead`'s job besides it: those at work, and those that were on it and are
    /// done.
    fn workers(&self, lead: &str) -> Vec<(&Thread, Stands)> {
        let job = self.teams.jobs.get(lead);
        let since = job.map_or(i64::MAX, |j| j.since);
        self.under(lead)
            .into_iter()
            .map(|t| (t, self.stands(t)))
            .filter(|(t, s)| s.live() || t.created_at >= since)
            .collect()
    }

    /// Whether `id` is on a job with others, its lead included.
    pub fn in_team(&self, id: &str) -> bool {
        !self.workers(&self.team_lead(id)).is_empty()
    }

    /// The others on `id`'s job, and how many of them wait on the user and how many work.
    pub fn team_count(&self, id: &str) -> Option<Others> {
        let lead = self.thread(&self.team_lead(id))?;
        let workers = self.workers(&lead.id);
        if workers.is_empty() {
            return None;
        }
        let mut others = Others::default();
        let all = std::iter::once((lead, self.stands(lead))).chain(workers);
        for (t, stands) in all.filter(|(t, _)| t.id != id) {
            others.ids.push(t.id.clone());
            match stands {
                Stands::NeedsYou => others.waiting += 1,
                s if s.live() => others.working += 1,
                _ => {}
            }
        }
        Some(others)
    }

    /// The job `lead` leads, for as long as anyone works for it.
    pub fn team_glance(&self, lead: &str) -> Option<Glance> {
        self.teams.jobs.get(lead)?;
        let workers = self.workers(lead);
        if !workers.iter().any(|(_, s)| s.live()) {
            return None;
        }
        let mut logos: Vec<AgentId> = vec![];
        for (t, _) in &workers {
            if !logos.contains(&t.agent) && logos.len() < LOGOS {
                logos.push(t.agent.clone());
            }
        }
        let steps: Vec<Option<Steps>> = match workers.len() <= FEW {
            true => (workers.iter())
                .map(|(t, s)| self.steps_of(&t.id, *s))
                .collect(),
            false => vec![],
        };
        let sum = |of: fn(&Steps) -> usize| steps.iter().flatten().map(of).sum::<usize>();
        let few = workers.len() <= FEW && sum(|s| s.all) <= STEPS;
        let agents = (
            (workers.iter())
                .filter(|(_, s)| *s == Stands::Finished)
                .count(),
            workers.len(),
        );
        let counts = few && steps.iter().all(Option::is_some);
        let (done, all) = match counts {
            true => (sum(|s| s.done), sum(|s| s.all)),
            false => agents,
        };
        Some(Glance {
            logos,
            squares: match few {
                true => Squares::Steps(workers.iter().map(|(_, s)| *s).zip(steps).collect()),
                false if workers.len() > DRAWN => Squares::Agents(vec![]),
                false => {
                    let mut all: Vec<Stands> = workers.iter().map(|(_, s)| *s).collect();
                    // Done first, so that the row fills from the left.
                    all.sort_by_key(|s| match s {
                        Stands::Finished => 0,
                        Stands::Stopped => 1,
                        Stands::Failed => 2,
                        Stands::NeedsYou => 3,
                        Stands::Working => 4,
                        Stands::Paused => 5,
                    });
                    Squares::Agents(all)
                }
            },
            done,
            all,
            steps: counts,
        })
    }

    /// How far `id`'s agent is with what it was last asked: by the to-do list it keeps, else by
    /// the step it said it's on.
    fn steps_of(&self, id: &str, stands: Stands) -> Option<Steps> {
        let of = self.live.get(id).and_then(|live| {
            let asked = (live.items.iter())
                .rposition(|i| matches!(i, Item::User { text, .. } if !team::is_news(text)));
            let calls = live.items.iter().skip(asked.map_or(0, |ix| ix + 1));
            Steps::of(calls.filter_map(|i| match i {
                Item::Tool {
                    title,
                    detail,
                    output,
                    status,
                    ..
                } if *status != ToolStatus::Denied => {
                    Some((title.as_str(), detail.as_str(), output.as_str()))
                }
                _ => None,
            }))
        });
        let steps = of.or_else(|| self.said_steps(id))?;
        Some(match stands {
            Stands::Finished => steps.ended(),
            _ => steps,
        })
    }

    /// The agents `t`'s own agent has at work, which have no thread in Trek.
    fn own_members(&self, t: &Thread) -> Vec<Member> {
        let Some(live) = self.live.get(&t.id) else {
            return vec![];
        };
        (live.own_at_work(&t.agent).into_iter())
            .map(|a| Member {
                id: t.id.clone(),
                title: a.name,
                agent: a.agent,
                stands: if a.needs_you {
                    Stands::NeedsYou
                } else {
                    Stands::Working
                },
                lead: false,
                doing: None,
                kind: None,
                steps: None,
                said: None,
                answer: None,
                row: Some(a.row),
                changing: vec![],
                shared: vec![],
                with: vec![],
                elapsed: Some(a.elapsed),
            })
            .collect()
    }

    /// The job `id` is on, with the agents' own sub-agents at work. `None`: nobody works for it,
    /// nor did.
    pub fn team_of(&self, id: &str) -> Option<Team> {
        let lead = self.thread(&self.team_lead(id))?;
        let workers = self.workers(&lead.id);
        let own: Vec<Member> = (std::iter::once(lead).chain(workers.iter().map(|(t, _)| *t)))
            .flat_map(|t| self.own_members(t))
            .collect();
        if workers.is_empty() && own.is_empty() {
            return None;
        }
        let job = self.teams.jobs.get(&lead.id);
        let all: Vec<(&Thread, Stands)> = std::iter::once((lead, self.stands(lead)))
            .chain(workers)
            .collect();
        let mut members: Vec<Member> = all
            .iter()
            .map(|(t, stands)| {
                let (kind, step) = (stands.live().then(|| self.step_of(&t.id)).flatten()).unzip();
                let waits = || {
                    let on = self.waiting_on(&t.id);
                    (!on.is_empty()).then(|| super::waiting_label(&on).shown().into_owned())
                };
                let is_lead = t.id == lead.id;
                let told = job.and_then(|j| j.told.get(&t.id));
                Member {
                    id: t.id.clone(),
                    title: t.title.clone(),
                    agent: t.agent.clone(),
                    stands: *stands,
                    lead: is_lead,
                    doing: match stands.live() {
                        true => waits().or(step),
                        false => None,
                    },
                    kind,
                    steps: (!is_lead).then(|| self.steps_of(&t.id, *stands)).flatten(),
                    said: told.filter(|_| !is_lead && stands.live()).cloned(),
                    answer: (*stands == Stands::Finished && !is_lead)
                        .then(|| self.answer_of(&t.id))
                        .flatten(),
                    row: None,
                    changing: vec![],
                    shared: vec![],
                    with: vec![],
                    elapsed: stands.live().then(|| self.at_it_for(t)),
                }
            })
            .collect();
        if let Some(job) = job {
            self.as_posted(&job.board, &mut members);
        }
        let since = job.map(|j| j.since).filter(|_| all.len() > 1);
        members.extend(own);
        // Each in the order it started, past who needs the user and before who is done.
        members[1..].sort_by_key(|m| m.stands);
        Some(Team {
            lead: lead.id.clone(),
            members,
            posts: job.map(|j| j.board.posts.clone()).unwrap_or_default(),
            since,
        })
    }

    /// The first line of `id`'s last answer.
    fn answer_of(&self, id: &str) -> Option<String> {
        let items = &self.live.get(id)?.items;
        let last = items.iter().rev().take(20).find_map(|i| match i {
            Item::Assistant { text } if !text.trim().is_empty() => Some(text),
            _ => None,
        })?;
        Some(first_line(last))
    }

    /// `by`'s agent tells the one in `to` `text`: shown while both are on one job, and not from
    /// outside it, whose words would take the place of the team's.
    pub(super) fn team_told(&mut self, by: &str, to: &str, text: &str) {
        let lead = self.team_lead(to);
        if self.team_lead(by) != lead {
            return;
        }
        let text: String = text.chars().take(WORDS).collect();
        let words = Words {
            at: self.now(),
            from: by.to_string(),
            to: Some(to.to_string()),
            asks: false,
            text: first_line(&text),
        };
        if let Some(job) = self.teams.jobs.get_mut(&lead) {
            job.told.insert(to.to_string(), words);
        }
    }

    /// The step `id`'s agent is on, and in words ("Edit src/dates.ts").
    fn step_of(&self, id: &str) -> Option<(ToolKind, String)> {
        let live = self.live.get(id)?;
        live.turn_started?;
        let step = (live.items.iter().rev())
            .take_while(|i| !matches!(i, Item::User { text, .. } if !team::is_news(text)))
            .find_map(|i| match i {
                // What it told the board and its own list isn't what it does.
                Item::Tool { title, .. }
                    if title == "Update plan"
                        || trek_ipc::team::TOOL_NAMES
                            .iter()
                            .any(|t| title.ends_with(t)) =>
                {
                    None
                }
                Item::Tool { title, detail, .. } => Some((title, detail)),
                _ => None,
            })?;
        let words = crate::activity::phrase(step.0, step.1, None);
        Some((
            crate::activity::tool_kind(step.0),
            words.shown().to_string(),
        ))
    }

    fn at_it_for(&self, t: &Thread) -> Duration {
        if t.parent_id.is_some() {
            return self.task_elapsed(&t.id);
        }
        let turn = self.live.get(&t.id).and_then(|l| l.turn_started);
        turn.map_or_else(
            || Duration::from_millis((self.now() - t.updated_at).max(0) as u64),
            |s| s.elapsed(),
        )
    }

    /// `caller`'s agent starts another: the job goes on, or begins.
    pub(super) fn team_grows(&mut self, caller: &str) {
        let up = self.thread(caller).and_then(|t| self.up_of(t));
        if let Some(up) = up.map(str::to_string) {
            self.teams.ups.insert(caller.to_string(), up);
        }
        let lead = self.team_lead(caller);
        let goes_on = self.teams.jobs.get(&lead).is_some_and(|j| {
            self.job_asked(&lead).is_none_or(|at| at <= j.since)
                || self.workers(&lead).iter().any(|(_, s)| s.live())
        });
        if goes_on {
            if let Some(job) = self.teams.jobs.get_mut(&lead) {
                job.stopped = false;
            }
            return;
        }
        let since = self.now();
        if let Err(e) = self.store.open_team_job(&lead, since) {
            tracing::warn!("keep that a job began: {e:#}");
        }
        let job = Job {
            since,
            ..Default::default()
        };
        self.teams.jobs.insert(lead, job);
    }

    /// Everyone on `lead`'s job stops, as by the user's Stop in each thread, and nobody is woken
    /// with how that went.
    pub fn stop_team(&mut self, lead: &str, cx: &mut Context<Self>) {
        if let Some(job) = self.teams.jobs.get_mut(lead) {
            job.stopped = true;
            job.board.hush();
        }
        let workers: Vec<(String, Option<String>)> = (self.workers(lead).into_iter())
            .filter(|(_, s)| s.live())
            .map(|(t, _)| (t.id.clone(), t.parent_id.clone()))
            .collect();
        // One that ends by itself just now is news to nobody either.
        for (id, _) in &workers {
            self.stop_awaiting(id);
        }
        let stop = |ws: &mut Self, id: &str, cx: &mut Context<Self>| {
            // One that waits for a limit to lift doesn't go on once it does.
            if !crate::machines::is_remote(id) {
                ws.end_pause(id, false, cx);
            }
            ws.interrupt(id, cx);
            ws.forget_wakes(id);
        };
        if (self.thread(lead)).is_some_and(|t| self.stands(t).live()) {
            stop(self, lead, cx);
        }
        self.forget_wakes(lead);
        for (id, _) in workers.iter().filter(|(_, parent)| parent.is_none()) {
            stop(self, id, cx);
        }
        // Sub-agents stopped with whoever they work for, without a report; those left over now.
        for (id, parent) in &workers {
            let left = (self.thread(id)).is_some_and(|t| self.stands(t).live());
            if let Some(parent) = parent.as_ref().filter(|_| left) {
                self.stop_children(parent, cx);
                self.forget_wakes(parent);
            }
        }
        cx.notify();
    }

    /// Whether the user has stopped everyone on `id`'s job since its last worker started.
    pub(super) fn team_stopped(&self, id: &str) -> bool {
        (self.teams.jobs.get(&self.team_lead(id))).is_some_and(|j| j.stopped)
    }

    /// Thread `id` is deleted, and what it posted with it.
    pub(super) fn team_forgets(&mut self, id: &str) {
        self.teams.jobs.remove(id);
        for job in self.teams.jobs.values_mut() {
            job.told.remove(id);
            job.board.forgets(id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::first_line;

    /// Agents open an answer with a rule, a heading or a list as readily as with a sentence.
    #[test]
    fn a_first_line_says_something() {
        for (text, line) in [
            ("All good.\nMore.", "All good."),
            (
                "---\n\n**Done**: Fixed `slug`.\n\n**Left**: nothing",
                "Done: Fixed slug.",
            ),
            ("---\n**Done**\n- Fixed the sum.", "Fixed the sum."),
            ("## Result\n\n> It holds.", "It holds."),
            ("```\n***\n```\n**3 of 4** pass", "3 of 4 pass"),
            ("# Only this", "Only this"),
            ("- -1 is right", "-1 is right"),
            ("---", ""),
        ] {
            assert_eq!(first_line(text), line, "{text:?}");
        }
    }
}
