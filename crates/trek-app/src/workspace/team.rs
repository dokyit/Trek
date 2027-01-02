//! A job several agents work on, as one team: who is on it and how each stands, for the bar above
//! its lead's composer and the Team tool (`panels::team`), and the board they share (`board`).
//!
//! A job is its lead, the thread the user wrote in, and every thread and sub-agent given work on
//! it, however deep, here and on other computers. It begins as the lead's first worker starts, and
//! a new one begins once the user has written there again and nobody is at work any more. Who is on
//! it is kept (`On`): a thread of an earlier job is on this one only once it's given work here,
//! and one the user goes on with alone after its job is over leaves it (`team_asked`).

mod board;
mod took;

use super::{TaskState, ThreadState, Workspace};
use crate::activity::ToolKind;
use crate::machines::{is_remote, local_id, split_id};
use board::Board;
use gpui_kit::Context;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;
use trek_core::AgentId;
use trek_core::store::{Item, TeamMember, Thread};
use trek_core::team::{self, Over, Post, Steps};
use trek_remote as tr;

pub use took::{Ask, Took};

/// How long after Stop all what comes from another computer is still of what was under way there:
/// a thread one of them was just starting, or an agent whose turn is over and whose own sub-agents
/// go on. Later it's somebody's doing since.
const LATE: i64 = 30_000;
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
    /// The job each thread was last given work on, by its id.
    on: HashMap<String, On>,
    /// Stopped with everyone on their job, and not written to since: no answer wakes them, not
    /// even one to what they had already sent, over a restart too.
    hushed: HashSet<String>,
}

#[derive(Default)]
struct Job {
    /// When it began (unix ms).
    since: i64,
    /// Everyone who was given work on it, in turn, those archived since too.
    members: Vec<String>,
    /// When the user stopped them all: one still starting on another computer stops as it comes.
    stopped: Option<i64>,
    /// When they were last stopped, whatever has begun since: a start from before it that only
    /// now comes back from another computer stops too.
    last_stop: Option<i64>,
    /// What each was last told by another on the job (`send_to_thread`).
    told: HashMap<String, Words>,
    board: Board,
}

/// A thread's place on a job.
#[derive(Debug, Clone)]
struct On {
    lead: String,
    /// Since when it works on it. From before the job began, it was on an earlier one.
    at: i64,
    /// When it left: the user went on with it alone.
    until: Option<i64>,
    /// When it was on this job before, and had left it: from and till.
    earlier: Vec<(i64, i64)>,
    /// It was done, and the user wrote to it while others went on: it holds no job open.
    own: bool,
    /// Stopped with everyone else before it was done, and given nothing to do since. And the turn
    /// it was on then, for one on another computer (`working_since`; `unseen`).
    halted: bool,
    turn: Option<i64>,
    /// On another computer, and its row doesn't show yet that the stop did all it's to do there
    /// (`stops_there`).
    stopping: bool,
    /// The stop for its agent's own sub-agents was sent there, over this connection.
    sent_again: bool,
}

/// When one was stopped whose row hadn't come from its computer yet, by its `On::turn`: that time,
/// below zero, until the row says what it was at.
fn unseen(turn: Option<i64>) -> Option<i64> {
    turn.filter(|at| *at < 0).map(|at| -at)
}

/// Whether two times another computer gave for when a turn began are of one turn: it works them
/// out anew for each row, to the second.
fn same_turn(a: Option<i64>, b: Option<i64>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => (a - b).abs() <= 1_000,
        (a, b) => a == b,
    }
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
        self.over().is_none()
    }

    /// How its work ended, if it has.
    pub fn over(self) -> Option<Over> {
        match self {
            Stands::NeedsYou | Stands::Working | Stands::Paused => None,
            Stands::Failed => Some(Over::Failed),
            Stands::Stopped => Some(Over::Stopped),
            Stands::Finished => Some(Over::Finished),
        }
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
    /// How the work of the one it asks ended: nobody answers it, unless that one is given more.
    pub over: Option<Over>,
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
    /// Every thread on this computer that worked on it, once each, and when (`Spans`): those
    /// archived too.
    pub worked: Vec<(String, Spans)>,
    /// Others worked on it on other computers: what they used isn't known here.
    pub elsewhere: bool,
}

/// From when till when a thread was on a job, each time it was: no end where it still is.
pub type Spans = Vec<(i64, Option<i64>)>;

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
    /// The jobs there were as Trek last quit, read off the main thread.
    pub(super) fn restore_teams(&mut self, cx: &mut Context<Self>) {
        // Before anything wakes an agent.
        self.teams.hushed = match self.store.hushed() {
            Ok(ids) => ids.into_iter().collect(),
            Err(e) => {
                tracing::warn!("read who was stopped with their job: {e:#}");
                Default::default()
            }
        };
        let store = self.store.clone();
        let read = cx.background_executor().spawn(async move {
            let jobs = store.team_jobs().unwrap_or_else(|e| {
                tracing::warn!("read the jobs run by several agents: {e:#}");
                vec![]
            });
            let members = store.team_members().unwrap_or_else(|e| {
                tracing::warn!("read who works on them: {e:#}");
                vec![]
            });
            let jobs: Vec<(String, Job)> = (jobs.into_iter())
                .map(|j| {
                    let job = Job {
                        since: j.since,
                        stopped: j.stopped,
                        last_stop: j.stopped,
                        board: Board::kept(),
                        ..Default::default()
                    };
                    (j.lead, job)
                })
                .collect();
            (jobs, members)
        });
        cx.spawn(async move |this, cx| {
            let (jobs, members) = read.await;
            let _ = this.update(cx, |ws, cx| ws.teams_restored(jobs, members, cx));
        })
        .detach();
    }

    /// What was read goes under what has begun meanwhile.
    fn teams_restored(
        &mut self,
        jobs: Vec<(String, Job)>,
        members: Vec<TeamMember>,
        cx: &mut Context<Self>,
    ) {
        let begun: HashSet<String> = self.teams.jobs.keys().cloned().collect();
        for (lead, job) in jobs {
            self.teams.jobs.entry(lead).or_insert(job);
        }
        for m in members {
            if self.teams.on.contains_key(&m.thread) {
                continue;
            }
            if let Some(job) = (self.teams.jobs.get_mut(&m.lead))
                .filter(|j| m.at >= j.since && !begun.contains(&m.lead))
            {
                job.members.push(m.thread.clone());
            }
            let on = On {
                lead: m.lead,
                at: m.at,
                until: m.until,
                earlier: m.earlier,
                own: m.own,
                halted: m.halted,
                turn: m.turn,
                stopping: m.stopping,
                sent_again: false,
            };
            self.teams.on.insert(m.thread, on);
        }
        // Computers that were heard from before this was read.
        let hosts: Vec<String> = (self.machines.list.iter())
            .map(|m| m.id().to_string())
            .collect();
        for host in hosts {
            self.team_there(&host, None, cx);
            self.stops_there(&host, true, cx);
        }
        cx.notify();
    }

    /// Thread `id`'s place on the job it's on now.
    fn on_job(&self, id: &str) -> Option<&On> {
        let on = self.teams.on.get(id).filter(|on| on.until.is_none())?;
        let job = self.teams.jobs.get(&on.lead)?;
        (on.at >= job.since).then_some(on)
    }

    /// The thread at the top of the job `id` is on: itself, when it's on no other's.
    pub fn team_lead(&self, id: &str) -> String {
        let lead = self.on_job(id).map(|on| on.lead.as_str());
        // Archived, it leads no more.
        lead.filter(|lead| self.thread(lead).is_some_and(|t| t.archived_at.is_none()))
            .unwrap_or(id)
            .to_string()
    }

    /// Everyone on `lead`'s job besides it, in the order they came to it. Of a thread on another
    /// computer, which leads none here, the sub-agents its row names.
    fn under(&self, lead: &str) -> Vec<&Thread> {
        let ids: Vec<String> = match self.teams.jobs.get(lead) {
            Some(job) => (job.members.iter())
                .filter(|id| self.on_job(id).is_some_and(|on| on.lead == lead))
                .cloned()
                .collect(),
            None if is_remote(lead) => self.sub_agents_there(lead),
            None => vec![],
        };
        (ids.iter().filter_map(|id| self.thread(id)))
            .filter(|t| t.side_of.is_none() && !t.for_board && t.archived_at.is_none())
            .collect()
    }

    /// The sub-agents at work under thread `id` on another computer, theirs too.
    fn sub_agents_there(&self, id: &str) -> Vec<String> {
        let Some((host, _)) = split_id(id) else {
            return vec![];
        };
        let mut out: Vec<String> = vec![];
        let mut next = vec![id.to_string()];
        while let Some(at) = next.pop() {
            let row = self.machines.row_any(&at);
            for kid in row.into_iter().flat_map(|r| &r.sub_agents) {
                let kid = kid.thread_id.as_deref().map(|tid| local_id(host, tid));
                if let Some(kid) = kid.filter(|k| k != id && !out.contains(k)) {
                    next.push(kid.clone());
                    out.push(kid);
                }
            }
        }
        out
    }

    /// The threads the work `lead` leads goes on in since it handed it off.
    fn line_of(&self, lead: &str) -> HashSet<String> {
        let mut line = HashSet::from([lead.to_string()]);
        for t in self.under(lead) {
            let goes_on = t.parent_id.is_none()
                && t.started_by.is_none()
                && (t.continued_from.as_deref()).is_some_and(|from| line.contains(from));
            if goes_on {
                line.insert(t.id.clone());
            }
        }
        line
    }

    /// When the user last wrote to `lead`'s agent: there, or in a thread it went on in.
    fn job_asked(&self, lead: &str) -> Option<i64> {
        (self.line_of(lead).iter())
            // The first message of one it went on in is the brief it was handed.
            .filter(|id| *id == lead || self.prompts(id) > 1)
            .filter_map(|id| self.last_asked(id))
            .max()
    }

    /// Whether `lead`'s job is still going: someone is at work on it, or its lead is with what
    /// they told it.
    fn under_way(&self, lead: &str) -> bool {
        let Some(job) = self.teams.jobs.get(lead) else {
            return false;
        };
        let on_it = |t: &Thread| self.on_job(&t.id).is_some_and(|on| !on.own);
        (self.workers(lead).iter()).any(|(t, s)| s.live() && on_it(t))
            || (self.job_asked(lead).is_none_or(|at| at <= job.since)
                && self.thread(lead).is_some_and(|t| self.stands(t).live()))
    }

    /// The user writes to `id`'s agent. Once its job is over, one on it goes on alone: it leaves
    /// the job, so that neither stops with the other. While others are at work on it, it stays.
    pub(super) fn team_asked(&mut self, id: &str) {
        let lead = self.team_lead(id);
        if !self.teams.jobs.contains_key(&lead) {
            return;
        }
        let under_way = self.under_way(&lead);
        let live = |ws: &Self, id: &str| ws.thread(id).is_some_and(|t| ws.stands(t).live());
        if id == lead {
            // A new request: those the user works with alone aren't of it.
            let alone: Vec<String> = match under_way {
                true => vec![],
                false => (self.workers(&lead).iter())
                    .filter(|(_, s)| s.live())
                    .map(|(t, _)| t.id.clone())
                    .collect(),
            };
            for id in alone {
                self.team_left(&id);
            }
        } else if live(self, id) {
            // It's told something about the work it's at.
        } else if !under_way {
            self.team_left(id);
        } else if !self.line_of(&lead).contains(id)
            && let Some(on) = self.teams.on.get_mut(id)
        {
            on.own = true;
            self.keep_member(id);
        }
    }

    /// Thread `id` is on no job from now.
    fn team_left(&mut self, id: &str) {
        let now = self.now();
        if let Some(on) = self.teams.on.get_mut(id) {
            on.until = Some(now);
        }
        self.keep_member(id);
    }

    fn keep_member(&self, id: &str) {
        let Some(on) = self.teams.on.get(id) else {
            return;
        };
        let member = TeamMember {
            thread: id.to_string(),
            lead: on.lead.clone(),
            at: on.at,
            until: on.until,
            earlier: on.earlier.clone(),
            own: on.own,
            halted: on.halted,
            turn: on.turn,
            stopping: on.stopping,
        };
        if let Err(e) = self.store.keep_team_member(&member) {
            tracing::warn!("keep who works on a job: {e:#}");
        }
    }

    /// Thread `id` was given work by `by`'s agent: it's on that one's job.
    pub(super) fn team_joins(&mut self, by: &str, id: &str) {
        let lead = self.team_lead(by);
        if id == lead || !self.teams.jobs.contains_key(&lead) {
            return;
        }
        if self.on_job(id).is_some_and(|on| on.lead == lead) {
            if let Some(on) = self.teams.on.get_mut(id).filter(|on| on.own) {
                on.own = false;
                self.keep_member(id);
            }
            self.halts(id, false);
            return;
        }
        // It led a job of its own: those at work on that come along.
        let along: Vec<String> = (self.workers(id).into_iter())
            .filter(|(t, s)| s.live() && self.teams.on.contains_key(&t.id))
            .map(|(t, _)| t.id.clone())
            .collect();
        if self.teams.jobs.remove(id).is_some()
            && let Err(e) = self.store.drop_team_job(id)
        {
            tracing::warn!("keep that a job is over: {e:#}");
        }
        let now = self.now();
        for id in std::iter::once(id.to_string()).chain(along) {
            let Some(job) = self.teams.jobs.get_mut(&lead) else {
                return;
            };
            if !job.members.contains(&id) {
                job.members.push(id.clone());
            }
            // Back on the job it had left: what it did on it before is still the job's.
            let was = (self.teams.on.get(&id)).filter(|on| on.lead == lead && on.at >= job.since);
            let earlier = was.map_or_else(Vec::new, |on| {
                let left = on.until.map(|until| (on.at, until));
                on.earlier.iter().copied().chain(left).collect()
            });
            let on = On {
                lead: lead.clone(),
                at: now.max(job.since),
                until: None,
                earlier,
                own: false,
                halted: false,
                turn: None,
                stopping: false,
                sent_again: false,
            };
            self.teams.on.insert(id.clone(), on);
            self.keep_member(&id);
        }
    }

    /// Thread `id` was stopped with everyone on its job before it was done; or has something to do
    /// again.
    fn halts(&mut self, id: &str, halted: bool) {
        let turn = (self.machines.row_any(id)).and_then(|r| r.working_since);
        let changes = |on: &&mut On| on.halted != halted || (!halted && on.stopping);
        let Some(on) = self.teams.on.get_mut(id).filter(changes) else {
            return;
        };
        (on.halted, on.turn, on.stopping, on.sent_again) = (halted, turn, false, false);
        self.keep_member(id);
    }

    /// Whether a stop has still something to do for `id` on its computer.
    fn stopping(&mut self, id: &str, stopping: bool) {
        if let Some(on) = (self.teams.on.get_mut(id)).filter(|on| on.stopping != stopping) {
            on.stopping = stopping;
            self.keep_member(id);
        }
    }

    pub(super) fn halted(&self, id: &str) -> bool {
        self.on_job(id).is_some_and(|on| on.halted)
    }

    /// `caller`'s agent sends thread `id` something to do: that puts it on its job, where it was
    /// started for that one or for an earlier one of the same lead. Not a thread of somebody
    /// else's it only writes to.
    pub(super) fn team_gives(&mut self, caller: &str, id: &str, started: bool) {
        let lead = self.team_lead(caller);
        let was_on = |by: &str| self.teams.on.get(id).is_some_and(|on| on.lead == by);
        let now_on = self.on_job(id).is_some_and(|on| on.lead == lead);
        if id == lead || !(started || now_on || (caller == lead && was_on(&lead))) {
            return;
        }
        self.team_grows(caller);
        self.team_joins(caller, id);
    }

    fn stands(&self, t: &Thread) -> Stands {
        if is_remote(&t.id) {
            return self.stands_there(t);
        }
        let stopped = self.stopped_by_user(&t.id) || self.halted(&t.id);
        if t.parent_id.is_some() {
            return match self.task_state(&t.id) {
                TaskState::NeedsYou => Stands::NeedsYou,
                TaskState::Running if t.paused.is_some() => Stands::Paused,
                TaskState::Running => Stands::Working,
                // It hit a limit, and takes its task back up once that lifts. (Done, as far as is
                // known before the transcript that says how it ended is read.)
                TaskState::Done | TaskState::Failed if self.resumes(&t.id) => Stands::Paused,
                // From an earlier run, before the transcript that says so is read.
                TaskState::Done | TaskState::Failed if self.halted(&t.id) => Stands::Stopped,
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

    /// Whether `id`, paused at a limit here, goes on by itself once that lifts.
    fn resumes(&self, id: &str) -> bool {
        self.held_back(id) && self.pause(id).is_some_and(|p| p.resume)
    }

    /// How `t`, a thread or a sub-agent on another computer, stands: as its row says.
    fn stands_there(&self, t: &Thread) -> Stands {
        let (id, tid) = (t.id.as_str(), split_id(&t.id).map(|(_, tid)| tid));
        // A sub-agent is at work for as long as the one it works for has it there.
        let out = (t.parent_id.as_deref())
            .and_then(|up| self.machines.row_any(up))
            .and_then(|r| (r.sub_agents.iter()).find(|k| k.thread_id.as_deref() == tid));
        let state = self.machine_thread_state(id);
        match state {
            ThreadState::NeedsApproval => Stands::NeedsYou,
            ThreadState::Working => Stands::Working,
            // Stopped with the others, nothing there takes it up again.
            ThreadState::Paused if self.halted(id) && !self.resumes_there(id) => Stands::Stopped,
            ThreadState::Paused => Stands::Paused,
            _ => match out.map(|k| k.state) {
                Some(tr::SubAgentState::NeedsYou) => Stands::NeedsYou,
                Some(tr::SubAgentState::Running) => Stands::Working,
                _ if state == ThreadState::Failed => Stands::Failed,
                _ if self.machine_cut(id).is_some() || self.stopped_by_user(id) => Stands::Stopped,
                _ if self.halted(id) => Stands::Stopped,
                _ => Stands::Finished,
            },
        }
    }

    /// Whether `id`, paused on another computer, goes on there by itself.
    fn resumes_there(&self, id: &str) -> bool {
        (self.machines.row_any(id))
            .is_some_and(|r| r.offline_wait.is_some() || r.pause.as_ref().is_some_and(|p| p.resume))
    }

    /// The threads on `lead`'s job besides it: those at work, and those that are done.
    fn workers(&self, lead: &str) -> Vec<(&Thread, Stands)> {
        (self.under(lead).into_iter())
            .map(|t| (t, self.stands(t)))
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
                } => Some((title.as_str(), detail.as_str(), output.as_str(), *status)),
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
                        true => waits().or(step).or_else(|| self.step_there(&t.id)),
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
        let worked = || {
            (job.into_iter().flat_map(|j| &j.members)).filter_map(|id| {
                let on = self.teams.on.get(id).filter(|on| on.lead == lead.id)?;
                let before = on.earlier.iter().map(|(at, until)| (*at, Some(*until)));
                Some((
                    id.clone(),
                    before.chain([(on.at, on.until)]).collect::<Spans>(),
                ))
            })
        };
        members.extend(own);
        // Each in the order it started, past who needs the user and before who is done.
        members[1..].sort_by_key(|m| m.stands);
        Some(Team {
            lead: lead.id.clone(),
            members,
            // Kept while the user has the board off, and not shown.
            posts: (job.filter(|_| self.board_on()))
                .map(|j| j.board.posts.clone())
                .unwrap_or_default(),
            since,
            worked: std::iter::once((lead.id.clone(), vec![(i64::MIN, None)]))
                .chain(worked().filter(|(id, _)| !is_remote(id)))
                .collect(),
            elsewhere: is_remote(&lead.id) || worked().any(|(id, _)| is_remote(&id)),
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
            over: None,
            text: first_line(&text),
        };
        if let Some(job) = self.teams.jobs.get_mut(&lead) {
            job.board.answered(by, to);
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
                Item::Tool { title, .. } if board::aside(title) => None,
                Item::Tool { title, detail, .. } => Some((title, detail)),
                _ => None,
            })?;
        let words = crate::activity::phrase(step.0, step.1, None);
        Some((
            crate::activity::tool_kind(step.0),
            words.shown().to_string(),
        ))
    }

    /// What `id`, on another computer, does as its row there says: its transcript isn't here
    /// unless an agent here started it.
    fn step_there(&self, id: &str) -> Option<String> {
        is_remote(id).then(|| self.machine_step(id)).flatten()
    }

    fn at_it_for(&self, t: &Thread) -> Duration {
        if is_remote(&t.id) {
            let there =
                (self.machines.working_for(&t.id)).or_else(|| self.machines.waited_for(&t.id));
            if let Some(there) = there {
                return there;
            }
        } else if t.parent_id.is_some() {
            return self.task_elapsed(&t.id);
        }
        let turn = self.live.get(&t.id).and_then(|l| l.turn_started);
        turn.map_or_else(
            || Duration::from_millis((self.now() - t.updated_at).max(0) as u64),
            |s| s.elapsed(),
        )
    }

    /// `caller`'s agent has started another: the job goes on, or begins. (Not before there is
    /// one: the board of the job before goes with this.)
    pub(super) fn team_grows(&mut self, caller: &str) {
        let lead = self.team_lead(caller);
        let goes_on = self.teams.jobs.get(&lead).is_some_and(|j| {
            self.job_asked(&lead).is_none_or(|at| at <= j.since) || self.under_way(&lead)
        });
        if goes_on {
            if let Some(job) = self.teams.jobs.get_mut(&lead)
                && job.stopped.take().is_some()
            {
                self.keep_stopped(&lead, None);
            }
            return;
        }
        // After all that was done on the one before, by any clock.
        let before = (self
            .teams
            .jobs
            .get(&lead)
            .into_iter()
            .flat_map(|j| &j.members))
        .filter_map(|id| self.teams.on.get(id))
        .map(|on| on.at + 1)
        .max();
        let last_stop = (self.teams.jobs.get(&lead)).and_then(|j| j.last_stop);
        let since = self.now().max(before.unwrap_or(0));
        if let Err(e) = self.store.open_team_job(&lead, since) {
            tracing::warn!("keep that a job began: {e:#}");
        }
        let job = Job {
            since,
            last_stop,
            ..Default::default()
        };
        self.teams.jobs.insert(lead, job);
    }

    fn keep_stopped(&self, lead: &str, at: Option<i64>) {
        if let Err(e) = self.store.stop_team_job(lead, at) {
            tracing::warn!("keep when a job was stopped: {e:#}");
        }
    }

    /// `caller`'s work goes on in another thread. Where it ran a job that's over and the user has
    /// asked something new since, that's the next one's: the old one's board, time and cost stay
    /// with the old one.
    pub(super) fn team_goes_over(&mut self, caller: &str) {
        if self.teams.jobs.contains_key(&self.team_lead(caller)) {
            self.team_grows(caller);
        }
    }

    /// Everyone on `lead`'s job stops, as by the user's Stop in each thread, and nobody is woken
    /// with how that went, nor with an answer from a thread off the job: each waits for the user.
    pub fn stop_team(&mut self, lead: &str, cx: &mut Context<Self>) {
        let now = self.now();
        if let Some(job) = self.teams.jobs.get_mut(lead) {
            (job.stopped, job.last_stop) = (Some(now), Some(now));
            job.board.hush();
            self.keep_stopped(lead, Some(now));
        }
        let workers: Vec<(String, Option<String>, bool)> = (self.workers(lead).into_iter())
            .map(|(t, s)| (t.id.clone(), t.parent_id.clone(), s.live()))
            .collect();
        let live = |ws: &Self, id: &str| ws.thread(id).is_some_and(|t| ws.stands(t).live());
        // One that ends by itself just now is news to nobody either.
        for id in std::iter::once(lead).chain(workers.iter().map(|(id, ..)| id.as_str())) {
            self.waits_for_none(id);
        }
        // A sub-agent paused at a limit has no turn for the stop of who it works for to end.
        for (id, ..) in workers.iter().filter(|w| w.2) {
            if !is_remote(id) && self.thread(id).is_some_and(|t| t.parent_id.is_some()) {
                self.end_pause(id, false, cx);
                self.forget_limited(id, cx);
            }
        }
        if live(self, lead) {
            self.stop_member(lead, cx);
        }
        self.forget_wakes(lead);
        for (id, ..) in workers.iter().filter(|w| w.2) {
            self.halts(id, true);
        }
        self.stop_unseen(lead, now);
        for (id, parent, at_work) in &workers {
            // A sub-agent stops with whoever it works for, without a report.
            let with = (parent.as_ref()).is_some_and(|up| {
                !is_remote(id) || up == lead || workers.iter().any(|w| w.0 == *up && w.2)
            });
            if *at_work && !with {
                self.stop_member(id, cx);
            }
            self.forget_wakes(id);
        }
        // Those left over now.
        for (id, parent, at_work) in &workers {
            if let Some(parent) = parent.as_ref().filter(|_| *at_work && !is_remote(id))
                && live(self, id)
            {
                self.stop_children(parent, cx);
                self.forget_wakes(parent);
            }
        }
        cx.notify();
    }

    /// Those on `lead`'s job on a computer that hasn't said since Trek started how they stand: they
    /// stop once it does (`seen_there`).
    fn stop_unseen(&mut self, lead: &str, now: i64) {
        let members = self.teams.jobs.get(lead).map(|j| j.members.clone());
        for id in members.unwrap_or_default() {
            let on_it = self.on_job(&id).is_some_and(|on| on.lead == lead);
            if !on_it || !is_remote(&id) || self.thread(&id).is_some() {
                continue;
            }
            self.waits_for_none(&id);
            if let Some(on) = self.teams.on.get_mut(&id) {
                (on.halted, on.turn, on.stopping) = (true, Some(-now), true);
            }
            self.keep_member(&id);
        }
    }

    /// The rows of those on computer `host` that were stopped before they came: what was under way
    /// there then stops now.
    fn seen_there(&mut self, host: &str, cx: &mut Context<Self>) {
        let seen: Vec<(String, i64)> = (self.teams.on.iter())
            .filter(|(id, _)| split_id(id).is_some_and(|(h, _)| h == host))
            .filter_map(|(id, on)| Some((id.clone(), unseen(on.turn)?)))
            .filter(|(id, _)| self.machines.reachable_row(id).is_some())
            .collect();
        let mut stop: Vec<(String, Option<String>)> = vec![];
        for (id, at) in seen {
            self.halts(&id, false);
            let began =
                (self.machines.reachable_row(&id)).map(|r| r.working_since.unwrap_or(r.updated_at));
            let Some(t) = self.thread(&id).filter(|t| self.stands(t).live()) else {
                continue;
            };
            if began.is_some_and(|began| began <= at) {
                let up = t.parent_id.clone();
                self.halts(&id, true);
                stop.push((id, up));
            }
        }
        // A sub-agent stops with whoever it works for, without a report.
        for (id, up) in &stop {
            if !(stop.iter()).any(|(of, _)| up.as_ref() == Some(of)) {
                self.stop_member(id, cx);
            }
        }
    }

    /// The user's Stop in `id`'s thread, which doesn't go on once a limit lifts either.
    pub(super) fn stop_member(&mut self, id: &str, cx: &mut Context<Self>) {
        if !is_remote(id) {
            self.end_pause(id, false, cx);
            self.interrupt(id, cx);
            return;
        }
        // There, Stop ends a turn and leaves a pause at a limit as it is: called off by itself.
        let paused = self
            .machines
            .reachable_row(id)
            .is_some_and(|r| r.pause.is_some());
        if paused && self.resumes_there(id) {
            self.machine_thread_action(id, tr::ThreadAction::CancelResume, cx);
        }
        // And it leaves the agent's own sub-agents at work: once the turn is over, a second one
        // ends those (`stops_there`).
        self.stopping(id, true);
        if let Some(on) = self.teams.on.get_mut(id) {
            on.sent_again = false;
        }
        self.interrupt(id, cx);
    }

    /// `id`'s agent waits to hear of no thread, on its job or off it, till it's written to again.
    fn waits_for_none(&mut self, id: &str) {
        self.stop_awaiting(id);
        let started: Vec<String> = (self.awaited.keys())
            .filter(|of| {
                self.thread(of)
                    .is_some_and(|t| t.started_by.as_deref() == Some(id))
            })
            .cloned()
            .collect();
        for of in started {
            self.stop_awaiting(&of);
        }
        let wrote: Vec<String> = (self.awaited_by.iter())
            .filter(|(_, by)| by.iter().any(|by| by == id))
            .map(|(of, _)| of.clone())
            .collect();
        for of in wrote {
            self.stop_awaiting_for(&of, id);
        }
        self.teams.hushed.insert(id.to_string());
        self.keep_hushed(id);
    }

    fn keep_hushed(&self, id: &str) {
        if let Err(e) = self.store.hush(id, self.team_hushed(id)) {
            tracing::warn!("keep that {id} waits for nobody: {e:#}");
        }
    }

    /// Whether `id` was stopped with everyone on its job and hasn't been written to since: what
    /// it had sent to others before brings it no answer.
    pub(super) fn team_hushed(&self, id: &str) -> bool {
        self.teams.hushed.contains(id)
    }

    /// `id`'s agent is sent something: it hears of others again, and what it does now no stop
    /// from before ends. `asked`: it's a request of the user's (`team_asked`).
    pub(super) fn team_sent(&mut self, id: &str, asked: bool) {
        if asked {
            self.team_asked(id);
        }
        if self.teams.hushed.remove(id) {
            self.keep_hushed(id);
        }
        self.halts(id, false);
    }

    /// Whether the user has stopped everyone on `id`'s job since `at`.
    pub(super) fn team_stopped_since(&self, id: &str, at: i64) -> bool {
        (self.teams.jobs.get(&self.team_lead(id)))
            .and_then(|j| j.last_stop)
            .is_some_and(|stop| stop >= at)
    }

    /// Rows of computer `host` came (`row`: of that thread there, and whether it's a new one;
    /// `None`: all of them). Threads and sub-agents started there by someone on a job here are on
    /// it too, and stop with it.
    pub(crate) fn team_there(
        &mut self,
        host: &str,
        row: Option<(&str, bool)>,
        cx: &mut Context<Self>,
    ) {
        let on_host = |id: &String| split_id(id).is_some_and(|(h, _)| h == host);
        if !(self.teams.jobs.values()).any(|j| j.members.iter().any(on_host)) {
            return;
        }
        // Each is looked at once, whether it went on a job or not.
        let mut seen: HashSet<String> = HashSet::new();
        // And those whose own rows came before the one of who started them.
        let mut joined: HashSet<String> = HashSet::new();
        loop {
            let Some(m) = self.machines.get(host) else {
                return;
            };
            let found = (m.rows.iter()).find_map(|r| {
                let up = [&r.parent_id, &r.started_by, &r.continued_from];
                let up = up.into_iter().flatten().next()?;
                let (id, by) = (local_id(host, &r.id), local_id(host, up));
                let came = row.is_none_or(|(tid, _)| r.id == tid);
                if !came && !joined.contains(&by) {
                    return None;
                }
                if self.teams.on.contains_key(&id) || seen.contains(&id) {
                    return None;
                }
                // On none once its lead is archived (`team_joins` goes by the same).
                let since = self.teams.jobs.get(&self.team_lead(&by))?.since;
                // By that computer's clock, if the turn that may have started it still runs.
                let turn = m.row_of(up).and_then(|r| r.working_since);
                let new = row.is_some_and(|(tid, new)| new && r.id == tid)
                    || r.updated_at >= turn.unwrap_or(since).min(since);
                new.then_some((by, id))
            });
            let Some((by, id)) = found else {
                break;
            };
            self.team_joins(&by, &id);
            seen.insert(id.clone());
            if self.on_job(&id).is_some() {
                joined.insert(id.clone());
            }
            let lead = self.team_lead(&id);
            let live = self.thread(&id).is_some_and(|t| self.stands(t).live());
            if live && self.stopped_late(&lead) {
                self.halts(&id, true);
                self.stop_member(&id, cx);
            }
        }
        // At work again since.
        let on: Vec<String> = (self.teams.on.iter())
            .filter(|(id, on)| on.halted && unseen(on.turn).is_none() && on_host(id))
            .filter(|(id, on)| {
                let now = self.machines.row_any(id).and_then(|r| r.working_since);
                now.is_some() && !same_turn(now, on.turn)
            })
            .map(|(id, _)| id.clone())
            .collect();
        for id in on {
            self.halts(&id, false);
        }
        // All of them come over a new connection: its caller sees to that (`back`).
        if row.is_some() {
            self.stops_there(host, false, cx);
        }
    }

    /// Whether what comes now from another computer may still be of what was under way there when
    /// everyone on `lead`'s job was stopped (`LATE`).
    fn stopped_late(&self, lead: &str) -> bool {
        (self.teams.jobs.get(lead))
            .and_then(|j| j.stopped)
            .is_some_and(|at| self.now() - at < LATE)
    }

    /// What the stops sent to computer `host` have still to do there, by its rows. `back`: it's
    /// connected anew, or Trek is, and what was sent before may never have got there.
    pub(crate) fn stops_there(&mut self, host: &str, back: bool, cx: &mut Context<Self>) {
        let stopping: Vec<(String, Option<i64>, bool)> = (self.teams.on.iter())
            .filter(|(_, on)| on.stopping && unseen(on.turn).is_none())
            .filter(|(id, _)| split_id(id).is_some_and(|(h, _)| h == host))
            .map(|(id, on)| (id.clone(), on.turn, self.stopped_late(&on.lead)))
            .collect();
        for (id, turn, late) in stopping {
            let Some(row) = self.machines.reachable_row(&id) else {
                continue;
            };
            let resumes = self.resumes_there(&id);
            let at_it = matches!(
                row.run_state,
                tr::RunState::Working | tr::RunState::NeedsYou
            );
            if crate::machines::waits(row) {
                // Its turn is over, and its agent's own sub-agents are out still: another stop ends
                // those, sent anew until the row shows they're done. Somebody may have set others
                // to work since.
                if !(late || row.interrupted) {
                    self.stopping(&id, false);
                } else if let Some(on) = self.teams.on.get_mut(&id)
                    && (back || !on.sent_again)
                {
                    on.sent_again = true;
                    self.interrupt(&id, cx);
                }
            } else if resumes || at_it {
                // (At work on another turn it's halted no more: `team_there`.)
                if back && (resumes || turn.is_some() && same_turn(row.working_since, turn)) {
                    self.stop_member(&id, cx);
                }
            } else if !late || row.pause.is_some() {
                self.stopping(&id, false);
            }
        }
        self.seen_there(host, cx);
    }

    /// Thread `id` is deleted, and what it posted with it.
    pub(super) fn team_forgets(&mut self, id: &str) {
        self.teams.jobs.remove(id);
        self.teams.on.retain(|of, on| of != id && on.lead != id);
        self.teams.hushed.remove(id);
        for job in self.teams.jobs.values_mut() {
            job.members.retain(|m| m != id);
            job.told.remove(id);
            job.board.forgets(id);
        }
    }

    /// How many threads were looked at to find those asked for, for tests.
    #[cfg(any(test, feature = "test-support"))]
    pub fn threads_looked_at(&self) -> usize {
        self.places.looked.get()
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
