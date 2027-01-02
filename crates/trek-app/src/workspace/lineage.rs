//! Threads an agent starts as the user's own (`start_thread`), and the thread its work moves to
//! when its context runs out (`handoff`). Unlike a sub-agent (`orchestrate`), such a thread is in
//! the sidebar like one the user started: it remembers the thread that started it
//! (`Thread::started_by`) or that it continues (`Thread::continued_from`), and both transcripts
//! carry a row linking the two (`trek_core::lineage`).
//!
//! The agent that started a thread can follow it (`list_threads`, `thread_status`, `read_thread`)
//! and message it (`send_to_thread`). A started thread runs with its starter's access level at
//! most, and chains of them are capped (`lineage::MAX_DEPTH`, `MAX_RUNNING`, `MAX_PER_REQUEST`,
//! `MAX_HANDOFFS_IN_A_ROW`).
//!
//! The same tools reach the user's other threads where `Permissions::other_threads` allows it: the
//! project's, or every one's (`reach`). An agent writes only where nobody has more access than
//! it would give a thread it started there (`may_message`), under its own thread's name
//! (`Queued::from_peer`), and hears how the turn its message went to ends (`awaited_by`), beside
//! whoever else waits for that thread. A message that waits goes only if that still holds then
//! (`is_held`).

pub(super) mod from_machines;
mod on_machines;

pub(crate) use from_machines::{MachineStart, SENT_FROM, sent_from_another_computer};

use super::follow_ups::When;
use super::orchestrate::TaskState;
use super::{Prefs, Route, UndoAction, Workspace, WorkspaceEvent};
use crate::ipc::{Call, Reply};
use crate::share::render::redact_secrets;
use gpui_kit::Context;
use serde_json::{Value, json};
use std::collections::HashSet;
use trek_core::google::{self, Driver};
use trek_core::lineage::{
    self, Link, MAX_DEPTH, MAX_HANDOFFS_IN_A_ROW, MAX_PER_REQUEST, MAX_RUNNING,
};
use trek_core::orchestrate::{self as orch, Outcome, Report};
use trek_core::queue::{self, Queued, Sender};
use trek_core::settings::OtherThreads;
use trek_core::store::{Item, Thread, now_ms};
use trek_core::{RunState, ThreadSource};
use trek_i18n::{Said, said, t};

/// Whether an agent started `t` (`start_thread`), or it took over another thread's work (`handoff`).
pub fn agent_started(t: &Thread) -> bool {
    t.started_by.is_some() || t.continued_from.is_some()
}

/// Where a thread an agent started stands, as its tools and its row say.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThreadState {
    Working,
    /// Waiting on the user: an approval, a question or a plan.
    NeedsApproval,
    /// Stopped at a usage limit until it resets.
    Paused,
    /// Cut off by a quit or a crash, and not picked up since.
    Interrupted,
    Finished,
    Failed,
}

/// Said of a thread whose worktree's folder is gone: it can't take a turn until the user brings
/// the folder back, or runs it in the project's folder, from the thread itself.
const WORKTREE_GONE: &str = "Its worktree folder is gone (removed, as after its branch merged), so it can't run again until the user restores it from the thread.";

/// Why a thread out of reach (`Workspace::within_reach`) can't be read or messaged.
pub(super) const OUT_OF_REACH: &str = "That thread is in another project. Only this project's threads, and ones linked to this one, are in reach, unless the user allows all projects in Settings › Permissions.";

/// Why an agent can't list, follow or message threads it didn't start (`OtherThreads::Off`).
const OTHERS_OFF: &str = "Agents reach only the threads they started, unless the user allows others in Settings › Permissions.";

/// What a thread's starter was last told of it (`Workspace::awaited`), and its state's key.
const INTERRUPTED: &str = "interrupted";
const PAUSED: &str = "paused";
/// News only: it goes on after a pause its starter was told of.
const CARRIED_ON: &str = "carried_on";

/// Whether `r` says a quit cut its thread off.
pub(super) fn says_cut_off(r: &Report) -> bool {
    r.thread.as_deref() == Some(INTERRUPTED)
}

/// How long a thread that goes on after a usage limit has to stay at it before its starter hears:
/// one that meets the limit again straight away didn't.
const CARRIES_ON_AFTER: std::time::Duration = std::time::Duration::from_secs(60);

/// Which threads `list_threads` was asked for.
#[derive(Clone, Copy)]
enum Listed {
    All,
    In(ThreadState),
}

/// Whose threads `list_threads` was asked for.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Scope {
    /// The caller's own: those its agent started.
    Mine,
    Project,
    All,
}

/// `text` is the user's own word in a thread, not news Trek woke its agent with nor a message
/// from another thread's agent.
pub(super) fn is_users(text: &str) -> bool {
    !orch::is_wake(text) && !queue::is_from_peer(text)
}

fn same_project(a: &Thread, b: &Thread) -> bool {
    a.project_id.is_some() && a.project_id == b.project_id
}

impl ThreadState {
    pub fn key(self) -> &'static str {
        match self {
            ThreadState::Working => "working",
            ThreadState::NeedsApproval => "waiting_for_approval",
            ThreadState::Paused => "paused",
            ThreadState::Interrupted => INTERRUPTED,
            ThreadState::Finished => "finished",
            ThreadState::Failed => "failed",
        }
    }

    pub fn label(self) -> Said {
        match self {
            ThreadState::Working => said!("mark-working"),
            ThreadState::NeedsApproval => said!("task-needs-you"),
            ThreadState::Paused => said!("thread-paused-at-limit"),
            ThreadState::Interrupted => said!("notice-interrupted"),
            ThreadState::Finished => said!("thread-finished"),
            ThreadState::Failed => said!("mark-failed"),
        }
    }
}

impl Workspace {
    /// One of the lineage tools, called by `caller`'s agent. `None`: the call waits on a thread
    /// (`read_thread` with `wait`), and its answer comes when that's done.
    pub(super) fn handle_thread_call(
        &mut self,
        call: &Call,
        cx: &mut Context<Self>,
    ) -> Option<Result<Value, String>> {
        let caller = call.thread.as_str();
        let text = |k: &str| {
            call.params
                .get(k)
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
        };
        let id = text("id").unwrap_or_default().to_string();
        let remote = crate::machines::is_remote(&id);
        Some(match call.method.as_str() {
            // On another computer paired with Trek: its answer comes once the machine's does.
            "start_thread" if text("machine").is_some() => {
                let machine = text("machine").unwrap_or_default();
                return self.start_on_machine_for(call, machine, cx);
            }
            "start_thread" => self.start_agent_thread(caller, &call.params, cx).map(|id| {
                let mut v = self.thread_json(&id, false);
                v["note"] = json!("It's in the user's sidebar and runs on its own. Follow it with thread_status or read_thread (wait true to wait for it); send it more with send_to_thread.");
                v
            }),
            "handoff" => self.handoff(caller, &call.params, cx).map(|id| {
                let mut v = self.thread_json(&id, false);
                v["note"] = json!("Handed off: the new thread has your brief and carries the work on. End your turn now, without doing more here.");
                v
            }),
            "list_threads" => self.list_threads(caller, &call.params),
            "thread_status" if remote => return self.machine_read(call, &id, false, cx),
            "thread_status" => {
                let status = self.thread_status(caller, &id);
                if status.is_ok() {
                    self.keep_from_muse_too(&id, caller, cx);
                }
                status
            }
            "read_thread" => {
                let wait = call.params.get("wait").and_then(Value::as_bool) == Some(true);
                // Not on a machine that can't be reached: it's answered with how it was last heard of.
                let reachable = !remote || self.machines.reachable_row(&id).is_some();
                if wait
                    && reachable
                    && self.reach(caller, &id).is_ok()
                    && self.thread_state(&id) == ThreadState::Working
                {
                    // A machine's thread: its transcript comes along, for the answer at the end.
                    if remote {
                        self.follow_machine_thread_quietly(&id, cx);
                    }
                    let waiters = self.thread_waiters.entry(id.clone()).or_default();
                    // Calls given up on since (their connections closed) wait no more.
                    waiters.retain(|(_, w)| !w.is_closed());
                    waiters.push((caller.to_string(), call.reply.clone()));
                    let wait = crate::ipc::wait_for(&call.params).min(self.longest_wait(caller));
                    let _ = call.reply.try_send(Reply::WaitingOnThread(id, wait));
                    return None;
                }
                if remote {
                    return self.machine_read(call, &id, true, cx);
                }
                let read = self.read_thread(caller, &id);
                if read.is_ok() {
                    self.keep_from_muse_too(&id, caller, cx);
                }
                // Read now, its news needn't wake the agent later.
                if read.is_ok() && self.thread_state(&id) != ThreadState::Working {
                    self.heard(caller, &id);
                }
                read
            }
            "send_to_thread" if remote => {
                return self.send_on_machine_for(call, &id, text("prompt"), text("when"), cx);
            }
            "send_to_thread" => {
                self.send_to_thread(caller, &id, text("prompt"), text("when"), cx)
            }
            other => Err(format!("Trek has no tool called {other}.")),
        })
    }

    /// `caller` as the sender of a message, by its title now.
    pub(super) fn sender(&self, caller: &str) -> Sender {
        Sender {
            thread: caller.to_string(),
            name: self
                .thread(caller)
                .map(|t| t.title.clone())
                .unwrap_or_default(),
        }
    }

    /// How many levels of agent-started threads (or sub-agents) `id` sits under.
    pub fn lineage_depth(&self, id: &str) -> usize {
        let up = |t: &str| {
            let t = self
                .thread(t)
                .cloned()
                .or_else(|| self.store.thread(t).ok().flatten())?;
            t.started_by.or(t.parent_id)
        };
        let here = lineage::depth(id, &up);
        let from_machines = &self.machines.agents.from_machines;
        if from_machines.is_empty() {
            return here;
        }
        // A chain an agent on another computer started goes on from how deep it was there: its
        // top, or the thread that top was handed off from (a handoff starts no deeper).
        let mut top = id.to_string();
        for _ in 0..=here {
            match up(&top) {
                Some(p) => top = p,
                None => break,
            }
        }
        for _ in 0..=16 {
            if let Some(start) = self.machine_start_of(&top) {
                return here + start.depth;
            }
            let before = self
                .thread(&top)
                .cloned()
                .or_else(|| self.store.thread(&top).ok().flatten())
                .and_then(|t| t.continued_from);
            match before {
                Some(p) => top = p,
                None => break,
            }
        }
        here
    }

    /// `caller` as a thread whose agent may start threads of the user's own: one the user can
    /// see in the sidebar (not a sub-agent or a side chat).
    fn may_spawn(&self, caller: &str, what: &str) -> Result<Thread, String> {
        let t = self
            .thread(caller)
            .cloned()
            .ok_or("This thread isn't in Trek any more.")?;
        if t.parent_id.is_some() {
            return Err(format!(
                "You're a sub-agent (started with delegate_task): you can't {what}. Do your task and report back; the agent that started you decides what's next."
            ));
        }
        if t.side_of.is_some() {
            return Err(format!("A side chat can't {what}."));
        }
        Ok(t)
    }

    /// Threads `caller`'s agent started (and their continuations), oldest first.
    /// Those on other computers paired with Trek too (`on_machines`).
    pub fn started_threads(&self, caller: &str) -> Vec<&Thread> {
        let mut out: Vec<&Thread> = self
            .threads
            .iter()
            .chain(self.machines.list.iter().flat_map(|m| m.threads.iter()))
            .filter(|t| {
                t.started_by.as_deref() == Some(caller)
                    || t.continued_from.as_deref() == Some(caller)
            })
            .collect();
        out.sort_by_key(|t| self.started_at(t));
        out
    }

    /// When the user last wrote in `id` (wake-ups, other agents' messages and asides don't count).
    pub(super) fn last_asked(&self, id: &str) -> Option<i64> {
        self.live.get(id).and_then(|l| {
            l.items.iter().rev().find_map(|i| match i {
                Item::User {
                    text,
                    at,
                    aside: false,
                    ..
                } if is_users(text) => Some(at.unwrap_or(0)),
                _ => None,
            })
        })
    }

    /// Messages `id` was sent that started its turns: its first (a brief, say) and the user's since.
    pub(super) fn prompts(&self, id: &str) -> usize {
        let items = match self.live.get(id).filter(|l| l.loaded) {
            Some(l) => l.items.to_vec(),
            None => self.store.items(id).unwrap_or_default(),
        };
        items
            .iter()
            .filter(|i| matches!(i, Item::User { text, aside: false, .. } if is_users(text)))
            .count()
    }

    /// Handoffs in a row that led to `id`, with no word from the user in any of the threads.
    fn handoffs_in_a_row(&self, id: &str) -> usize {
        let mut n = 0;
        let mut at = id.to_string();
        while let Some(t) = self
            .thread(&at)
            .cloned()
            .or_else(|| self.store.thread(&at).ok().flatten())
        {
            let Some(from) = t.continued_from.clone() else {
                break;
            };
            // The user (or the agent that started it) said something there besides the brief.
            if self.prompts(&at) > 1 || n > 16 {
                break;
            }
            n += 1;
            at = from;
        }
        n
    }

    /// `caller`, if its agent may start another thread now: not too deep a chain of them, not
    /// too many at work, nor started since the user's last message (here and on other computers
    /// alike, starts a machine hasn't answered yet included).
    fn start_caps(&self, caller: &str) -> Result<Thread, String> {
        let parent = self.may_spawn(caller, "start threads")?;
        let depth = self.lineage_depth(caller);
        if depth >= MAX_DEPTH {
            return Err(format!(
                "This thread is {depth} levels down a chain of threads that agents started, and Trek allows no deeper: do this part yourself, or leave it for the user."
            ));
        }
        let asked = self.starting(caller);
        let running = asked
            + self
                .started_threads(caller)
                .into_iter()
                .filter(|t| {
                    t.started_by.as_deref() == Some(caller)
                        && self.thread_state(&t.id) == ThreadState::Working
                })
                .count();
        if running >= MAX_RUNNING {
            return Err(format!(
                "This thread already has {running} threads it started at work, the most Trek allows at once. Wait for one to finish (read_thread with wait true), then start the next."
            ));
        }
        let since = self.last_asked(caller);
        let started = asked
            + self
                .started_threads(caller)
                .into_iter()
                .filter(|t| {
                    t.continued_from.is_none() && since.is_none_or(|s| self.started_at(t) >= s)
                })
                .count();
        if started >= MAX_PER_REQUEST {
            return Err(format!(
                "You've started {MAX_PER_REQUEST} threads since the user's last message, the most Trek allows. Report what you have and let the user decide what's next."
            ));
        }
        Ok(parent)
    }

    /// Start a thread of the user's own for `caller`'s agent, as `params` ask (`start_thread`).
    /// Returns its id.
    pub fn start_agent_thread(
        &mut self,
        caller: &str,
        params: &Value,
        cx: &mut Context<Self>,
    ) -> Result<String, String> {
        let parent = self.start_caps(caller)?;
        let text = |k: &str| {
            params
                .get(k)
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
        };
        let prompt = text("prompt")
            .ok_or("start_thread needs a prompt: the thread's whole task, complete on its own.")?;
        let title = text("title").map(|t| t.chars().take(80).collect::<String>());
        let notify = params.get("notify").and_then(Value::as_bool) != Some(false);
        // A Google thread on a personal plan would be woken by the thread's news (`trek_core::google`).
        if notify {
            google::check(&parent.agent, parent.cwd.as_deref(), Driver::Orchestrator)?;
        }
        let agent = self.resolve_agent(text("agent"), &parent.agent)?;
        google::check(&agent, parent.cwd.as_deref(), Driver::StartThread)?;
        let (model, effort) = self.pick_model(&agent, &parent, text("model"), text("effort"))?;
        let account = self.account_after(&parent, &agent);
        if let Some(why) = self.at_limit(&agent, account.as_deref(), model.as_deref()) {
            return Err(why);
        }
        // Another project Trek knows, by name or folder; else this thread's (its main checkout,
        // for a thread in a worktree: the new thread gets a worktree of its own, or none).
        let own = self.draft_folder(&parent);
        let folder = match text("project") {
            Some(p) => Some(self.find_project(p)?),
            None => own.clone(),
        };
        let elsewhere = folder != own;
        let worktree = params.get("worktree").and_then(Value::as_bool) == Some(true);
        // Its starter hears when it's done unless it asked not to (`notify`, above).
        if worktree && !super::in_repo(folder.as_deref()) {
            let name = folder
                .as_deref()
                .map(trek_core::paths::tildify)
                .unwrap_or_else(|| "This thread's folder".into());
            return Err(format!(
                "{name} isn't a git repository, so there's no worktree to make: start it without worktree."
            ));
        }
        let prefs = Prefs {
            agent,
            model,
            effort,
            // Never more access than the thread that starts it has, and in another project,
            // asking first (`started_level`).
            hand_holding: started_level(parent.hand_holding, elsewhere),
            // In plan mode, it plans too: nothing it does goes past what its starter may do.
            plan: self.live.get(caller).is_some_and(|l| l.plan),
            fast: false,
            worktree,
            account,
        };
        self.team_grows(caller);
        let by = caller.to_string();
        let named = title.clone();
        // What its starter knows is in its prompt.
        let kept_from_muse = self.kept_from_muse(&parent);
        // Only one of Muse's that the person let have Trek's tools gets here.
        let muse = (parent.from_muse, parent.muse_allowed);
        // A worktree's branch is named after the title when there is one.
        let id = self
            .make_thread(
                folder,
                prefs,
                title.as_deref().unwrap_or(prompt),
                false,
                move |t| {
                    t.started_by = Some(by);
                    t.notify_starter = notify;
                    t.kept_from_muse = kept_from_muse;
                    (t.from_muse, t.muse_allowed) = muse;
                    if let Some(title) = named {
                        t.title = title;
                    }
                },
                cx,
            )
            .map_err(|e| e.to_string())?;
        self.team_joins(caller, &id);
        let new_title = self
            .thread(&id)
            .map(|t| t.title.clone())
            .unwrap_or_default();
        self.link_rows(
            caller,
            &parent.title,
            Link::Started,
            &id,
            &new_title,
            Link::StartedBy,
            cx,
        );
        if notify {
            self.await_thread(&id);
        }
        let first = Queued::sent_by(self.sender(caller), prompt);
        self.deliver(&id, first, None, false, cx);
        Ok(id)
    }

    /// The folder of the project `name` (by name, or by path) among those Trek knows.
    fn find_project(&self, name: &str) -> Result<std::path::PathBuf, String> {
        let want = std::path::Path::new(name);
        let found = self
            .projects
            .iter()
            .find(|p| p.path == want || trek_core::paths::tildify(&p.path) == name)
            .or_else(|| {
                self.projects
                    .iter()
                    .find(|p| p.name.eq_ignore_ascii_case(name))
            });
        match found {
            Some(p) if p.path.is_dir() => Ok(p.path.clone()),
            Some(p) => Err(format!(
                "The project “{}” isn't at {} any more.",
                p.name,
                p.path.display()
            )),
            None => {
                let known: Vec<String> = self
                    .workspace_projects()
                    .iter()
                    .map(|p| format!("{} ({})", p.name, trek_core::paths::tildify(&p.path)))
                    .collect();
                Err(format!(
                    "Trek knows no project “{name}”. These it knows: {}.",
                    if known.is_empty() {
                        "none yet".to_string()
                    } else {
                        known.join(", ")
                    }
                ))
            }
        }
    }

    /// The rows linking `from` and `to`: `from_link` in `from`'s transcript (after its agent's
    /// call), `to_link` at the start of `to`'s.
    #[allow(clippy::too_many_arguments)]
    fn link_rows(
        &mut self,
        from: &str,
        from_title: &str,
        from_link: Link,
        to: &str,
        to_title: &str,
        to_link: Link,
        cx: &mut Context<Self>,
    ) {
        if let Some(live) = self.live.get_mut(to) {
            live.items.push(lineage::row(to_link, from, from_title));
            live.revision += 1;
        }
        self.persist_items(to, cx);
        self.push_row(from, lineage::row(from_link, to, to_title), cx);
    }

    /// Move `caller`'s work to a fresh thread with the brief its agent wrote (`handoff`). The new
    /// thread works in the same folder (worktree and all) and is shown if `caller` was. Returns
    /// its id.
    pub fn handoff(
        &mut self,
        caller: &str,
        params: &Value,
        cx: &mut Context<Self>,
    ) -> Result<String, String> {
        let parent = self.may_spawn(caller, "hand off")?;
        crate::privacy::count_action("handoff");
        let text = |k: &str| {
            params
                .get(k)
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
        };
        let brief = text("brief").ok_or("handoff needs a brief: the goal, what's done, decisions, the files that matter and the next steps, complete on its own.")?;
        let since = self.last_asked(caller);
        if let Some(done) = self.threads.iter().find(|t| {
            t.continued_from.as_deref() == Some(caller) && since.is_none_or(|s| t.created_at >= s)
        }) {
            return Err(format!(
                "This thread already handed off to “{}” (id {}). End your turn: the work goes on there.",
                done.title, done.id
            ));
        }
        let row = self.handoffs_in_a_row(caller);
        if row >= MAX_HANDOFFS_IN_A_ROW {
            return Err(format!(
                "This work has been handed off {row} times in a row without a word from the user, the most Trek allows. Stop here and tell the user where things stand."
            ));
        }
        let agent = self.resolve_agent(text("agent"), &parent.agent)?;
        google::check(&agent, parent.cwd.as_deref(), Driver::Handoff)?;
        let (model, effort) = self.pick_model(&agent, &parent, text("model"), text("effort"))?;
        let account = self.account_after(&parent, &agent);
        if let Some(why) = self.at_limit(&agent, account.as_deref(), model.as_deref()) {
            return Err(why);
        }
        // Its project's, as a fork's is: it works in the same folder, worktree and all.
        let project = self.project_dir(&parent);
        let mut t = self
            .store
            .create_thread(
                project.as_deref(),
                agent,
                model,
                effort,
                self.level_for(Some(caller), parent.hand_holding),
            )
            .map_err(|e| format!("Couldn't start the new thread: {e}"))?;
        t.title = text("title")
            .map(|t| t.chars().take(80).collect())
            .unwrap_or_else(|| parent.title.clone());
        t.account = account;
        t.cwd = parent.cwd.clone();
        t.worktree = parent.worktree.clone();
        // The thread that started this one follows its continuation too.
        t.started_by = parent.started_by.clone();
        t.continued_from = Some(caller.to_string());
        // An editor chat's work goes on in another editor chat.
        t.editor_chat = parent.editor_chat;
        (t.from_muse, t.muse_allowed) = (parent.from_muse, parent.muse_allowed);
        t.kept_from_muse = self.kept_from_muse(&parent);
        self.store
            .save_thread(&t)
            .map_err(|e| format!("Couldn't start the new thread: {e}"))?;
        let (id, title) = (t.id.clone(), t.title.clone());
        self.reload(cx);
        self.team_goes_over(caller);
        self.team_joins(caller, &id);
        let (plan, fast) = self
            .live
            .get(caller)
            .map_or((false, false), |l| (l.plan, l.fast));
        let live = self.live.entry(id.clone()).or_default();
        live.loaded = true;
        live.plan = plan;
        live.fast = fast;
        self.link_rows(
            caller,
            &parent.title,
            Link::ContinuedIn,
            &id,
            &title,
            Link::ContinuedFrom,
            cx,
        );
        // The old thread's turn ending isn't news: its work goes on in the new one. (A handoff's
        // thread wakes nobody: the thread it continues is done.)
        if let Some(l) = self
            .live
            .get_mut(caller)
            .filter(|l| l.turn_started.is_some())
        {
            l.quiet_turn = true;
        }
        // The new thread can search this one's transcript for anything exact the brief left out.
        let log = self.transcript_log(caller, cx);
        let from = log
            .as_ref()
            .map(|(path, lines)| (caller, path.as_path(), *lines));
        let first = Queued::sent_by(self.sender(caller), lineage::handoff_prompt(brief, from));
        self.deliver(&id, first, None, false, cx);
        // The user looking at the old thread follows the work to the new one; anywhere else, a
        // toast says where it went.
        if self.in_main(caller) {
            // Taken off it by its own handoff, the user has seen all it has to say: its last
            // words (the agent's own "handed off") leave it read.
            match self
                .live
                .get_mut(caller)
                .filter(|l| l.turn_started.is_some())
            {
                Some(l) => l.seen_at_turn_end = true,
                None => {
                    self.mutate_thread(caller, cx, |t| t.last_seen_at = now_ms().max(t.updated_at))
                }
            }
            if !self.split_hand_off(caller, &id, cx) {
                self.open_thread_here(&id, cx);
            }
        } else {
            cx.emit(WorkspaceEvent::Toast {
                message: t!("handed-off", title = title),
                undo: Some(UndoAction::OpenThread(id.clone())),
            });
        }
        Ok(id)
    }

    /// Whether `other` is near enough for `caller`'s agent, which may always read its transcript
    /// then: any thread where the user allows every project's, else one of the same project or one
    /// linked to it (the thread it continues or was started by, its parent or side chat). A bot's
    /// own access says what it reads, so every project's doesn't bring bots any, nor theirs to
    /// others.
    pub(super) fn within_reach(&self, caller: &Thread, other: &Thread) -> bool {
        let linked = |a: &Thread, b: &Thread| {
            [&a.continued_from, &a.started_by, &a.parent_id, &a.side_of]
                .iter()
                .any(|l| l.as_deref() == Some(b.id.as_str()))
        };
        let bots = |t: &Thread| self.thread_bot(&t.id).is_some();
        (self.settings.permissions.other_threads == OtherThreads::All
            && !bots(caller)
            && !bots(other))
            || same_project(caller, other)
            || linked(caller, other)
            || linked(other, caller)
    }

    /// `id`, if `caller`'s agent may follow it: a thread it started or handed off to, another
    /// `within_reach` if the user allows others, or on another computer, one it started there.
    fn reach(&self, caller: &str, id: &str) -> Result<&Thread, String> {
        if crate::machines::is_remote(id) {
            return self.follows_on_machine(caller, id);
        }
        if id == caller {
            return Err("That's this thread: transcript_read reads it.".into());
        }
        let stored = || self.store.thread(id).ok().flatten();
        let Some(t) = self.thread(id).cloned().or_else(stored) else {
            return Err(format!(
                "Trek has no thread “{id}”. list_threads finds threads and their ids."
            ));
        };
        let me = (self.thread(caller)).ok_or("This thread isn't in Trek any more.")?;
        let ours = [&t.started_by, &t.continued_from]
            .iter()
            .any(|l| l.as_deref() == Some(caller));
        if !ours && self.settings.permissions.other_threads == OtherThreads::Off {
            return Err(format!(
                "This thread didn't start the thread “{id}”. {OTHERS_OFF}"
            ));
        }
        if !self.within_reach(me, &t) {
            return Err(OUT_OF_REACH.into());
        }
        // A bot works within its own access, which a thread's level doesn't tell, and on what
        // comes from outside.
        if self.thread_bot(id).is_some() {
            return Err(
                "That thread is a bot's: only the user follows it and writes there.".into(),
            );
        }
        self.thread(id).ok_or_else(|| {
            "That thread was archived or deleted. transcript_read still reads an archived one."
                .to_string()
        })
    }

    /// Whether `caller`'s agent may send `t`, which it didn't start, a message now: where it may
    /// write (`may_write`), and not time after time with no word from the user.
    fn may_message(&self, caller: &str, t: &Thread) -> Result<(), String> {
        // One it handed off to.
        if self.settings.permissions.other_threads == OtherThreads::Off {
            return Err(format!(
                "You can only message threads you started with start_thread. {OTHERS_OFF}"
            ));
        }
        let me = self.may_spawn(caller, "message other threads")?;
        self.may_speak_to(&me, t, self.plans(caller))?;
        // Its answer would wake this thread by itself (`trek_core::google`).
        google::check(&me.agent, me.cwd.as_deref(), Driver::Orchestrator)?;
        // Whatever turn its agent has taken on its own since (`follow_ups`).
        if self.live.get(&t.id).is_some_and(|l| l.stopped) {
            return Err("The user stopped that thread, and it stays so until they write there. Tell them what you'd have sent.".into());
        }
        if self.live.get(caller).map_or(0, |l| l.sent_to_peers) >= MAX_PER_REQUEST {
            return Err(format!(
                "You've sent {MAX_PER_REQUEST} messages to other threads since the user's last message, the most Trek allows. Report what you have and let the user decide what's next."
            ));
        }
        Ok(())
    }

    /// Whether what `me`'s agent says may be put in front of `t`'s, which it didn't start: as a
    /// message, or as a post on the board they share (`team::board`). One rule for both. `planned`
    /// as in `may_write`.
    pub(super) fn may_speak_to(
        &self,
        me: &Thread,
        t: &Thread,
        planned: bool,
    ) -> Result<(), String> {
        self.may_spawn(&me.id, "message other threads")?;
        if me.editor_chat || me.for_board {
            return Err(
                "This is one of the editor's chats or a design's: it sends no messages to other threads."
                    .into(),
            );
        }
        if t.parent_id.is_some() || t.side_of.is_some() || t.editor_chat || t.for_board {
            return Err("That's a sub-agent, a side chat, one of the editor's or a design's: it takes no messages from other threads.".into());
        }
        // As for another computer (`machine_start`): there, nothing would tell Muse's words from
        // the user's work.
        if self.muse_wrote_in(&me.id) || self.secret_muse_behind(&me.id) {
            return Err(
                "Muse had a say in this thread, so it can't send messages to other threads.".into(),
            );
        }
        self.may_write(me, t, planned)
    }

    /// Whether `me`'s agent may write to `t`, which it didn't start, as the setting and the two
    /// threads stand: only in reach, and where its words lead to no more than it may do itself.
    /// `planned`: it plans, or did as it wrote.
    fn may_write(&self, me: &Thread, t: &Thread, planned: bool) -> Result<(), String> {
        if self.settings.permissions.other_threads == OtherThreads::Off {
            return Err(OTHERS_OFF.into());
        }
        if !self.within_reach(me, t) {
            return Err(OUT_OF_REACH.into());
        }
        // As for a thread it starts there.
        let level = started_level(me.hand_holding, !same_project(me, t));
        if t.hand_holding > level {
            return Err(match level == me.hand_holding {
                true => format!(
                    "That thread has more access ({}) than this one ({}), so only the user can write there.",
                    t.hand_holding.label(),
                    level.label()
                ),
                false => format!(
                    "That thread is in another project and has more access ({}) than this one has there ({}), so only the user can write there.",
                    t.hand_holding.label(),
                    level.label()
                ),
            });
        }
        if planned && !self.plans(&t.id) {
            return Err("This thread is in plan mode and that one isn't: a message there could change things. Leave it for the user.".into());
        }
        let brought = self.rules_from_machines(&me.id);
        if !brought.is_empty() {
            let theirs = self.rules_from_machines(&t.id);
            if brought.iter().any(|r| !theirs.contains(r)) {
                return Err("This thread keeps to another computer's rules, which that one doesn't have, so only the user can write there.".into());
            }
        }
        Ok(())
    }

    fn plans(&self, id: &str) -> bool {
        self.live.get(id).is_some_and(|l| l.plan)
    }

    /// Whether `q`, waiting in `id`, stays there for the user to send: an agent it's from didn't
    /// start the thread and may not write there now, or its own thread is gone.
    pub(super) fn is_held(&self, id: &str, q: &Queued) -> bool {
        let may = |by: &String| {
            let (Some(me), Some(t)) = (self.thread(by), self.thread(id)) else {
                return false;
            };
            self.may_write(me, t, q.planned || self.plans(by)).is_ok()
        };
        !q.by_hand && !q.awaited_by.iter().all(may)
    }

    /// Where thread `id` stands.
    pub fn thread_state(&self, id: &str) -> ThreadState {
        // One an agent here started on another computer: as its row says there.
        if crate::machines::is_remote(id) && self.agent_started_there(id) {
            return self.machine_thread_state(id);
        }
        let Some(t) = self.thread(id) else {
            return ThreadState::Finished;
        };
        let live = self.live.get(id);
        if t.run_state == RunState::NeedsYou || live.is_some_and(|l| !l.permissions.is_empty()) {
            return ThreadState::NeedsApproval;
        }
        if t.paused.is_some() {
            return ThreadState::Paused;
        }
        let busy = live.is_some_and(|l| {
            l.turn_started.is_some() || l.preparing || l.background_agents().next().is_some()
        });
        // Messages waiting to go are work on its way (behind a turn, or once its history is read
        // or its agent updated). Not ones held because its worktree's folder is gone: those wait
        // on the user, for as long as it takes, with no turn and no process behind them.
        // Nor ones agents sent that a stop or a failure left here: they wait on the user too.
        let queued = live.is_some_and(|l| {
            l.queued.iter().any(|q| !q.from_agent())
                || (!l.queued.is_empty() && self.holds_queue(id))
        }) && !super::worktree_missing(t);
        if busy || queued || t.run_state == RunState::Working || self.waiting(id) {
            return ThreadState::Working;
        }
        if t.run_state == RunState::Failed {
            return ThreadState::Failed;
        }
        // Left as it is by the user, it still didn't finish.
        if self.left_cut_off(id) || self.interrupted_offer(id).is_some_and(|o| o.open()) {
            return ThreadState::Interrupted;
        }
        ThreadState::Finished
    }

    /// Whether `id` ended as it did because the user stopped it.
    pub fn stopped_by_user(&self, id: &str) -> bool {
        self.live.get(id).is_some_and(|l| {
            l.stopped
                || matches!(l.items.last(), Some(Item::Notice { text }) if *text == trek_core::store::INTERRUPTED)
        })
    }

    /// How `id` stands, in words: one the user stopped isn't finished, nor did it fail.
    pub fn thread_stands(&self, id: &str) -> Said {
        match self.thread_state(id) {
            ThreadState::Finished | ThreadState::Failed
                if self.stopped_by_user(id) || self.halted(id) =>
            {
                said!("notice-stopped")
            }
            state => state.label(),
        }
    }

    /// The agent that started `id` waits to hear how its work goes, over a restart too.
    pub(super) fn await_thread(&mut self, id: &str) {
        self.awaited.entry(id.to_string()).or_insert(None);
        if let Err(e) = self.store.await_thread(id) {
            tracing::warn!("keep that {id} is awaited: {e:#}");
        }
    }

    /// Nobody waits to hear of `id` any more.
    pub(super) fn stop_awaiting(&mut self, id: &str) {
        if self.awaited.remove(id).is_some()
            && let Err(e) = self.store.stop_awaiting(id)
        {
            tracing::warn!("stop awaiting {id}: {e:#}");
        }
        for by in self.awaited_by.remove(id).unwrap_or_default() {
            self.stop_awaiting_reply(id, &by);
        }
    }

    /// `by`'s agent, which didn't start `id`, wrote there: it waits to hear how the turn its
    /// message goes to ends, over a restart too.
    pub(super) fn await_reply(&mut self, id: &str, by: &str) {
        if self.team_hushed(by) {
            return self.stop_awaiting_for(id, by);
        }
        let waiting = self.awaited_by.entry(id.to_string()).or_default();
        if !waiting.iter().any(|w| w == by) {
            waiting.push(by.to_string());
        }
        if let Err(e) = self.store.await_reply(id, by) {
            tracing::warn!("keep that {by} awaits {id}: {e:#}");
        }
    }

    /// `by`'s message to `id` didn't go after all: it waits for no answer.
    pub(super) fn stop_awaiting_for(&mut self, id: &str, by: &str) {
        if let Some(waiting) = self.awaited_by.get_mut(id) {
            waiting.retain(|w| w != by);
            if waiting.is_empty() {
                self.awaited_by.remove(id);
            }
        }
        self.stop_awaiting_reply(id, by);
    }

    fn stop_awaiting_reply(&self, id: &str, by: &str) {
        if let Err(e) = self.store.stop_awaiting_reply(id, by) {
            tracing::warn!("stop awaiting {id} for {by}: {e:#}");
        }
    }

    fn set_told(&mut self, id: &str, told: Option<&str>) {
        let Some(t) = self.awaited.get_mut(id) else {
            return;
        };
        *t = told.map(str::to_string);
        if let Err(e) = self.store.told_of_awaited(id, told) {
            tracing::warn!("keep what was told of {id}: {e:#}");
        }
    }

    fn told(&self, id: &str) -> Option<&str> {
        self.awaited.get(id)?.as_deref()
    }

    /// At launch, before `restore_wakes`: the threads agents wait to hear of, as the last run left
    /// them. For each the quit cut off, a report of that is held for its starter, in place of any
    /// older news it hadn't heard; once, however often Trek starts before it's picked up.
    pub(super) fn restore_awaited(&mut self) {
        let awaited = self.store.awaited_threads().unwrap_or_else(|e| {
            tracing::warn!("read awaited threads: {e:#}");
            vec![]
        });
        for (id, told) in awaited {
            // One on another computer has no row until that computer is heard from.
            let remote = crate::machines::is_remote(&id);
            let known = match remote {
                true => self.machines.started_here(&id),
                false => self.thread(&id).is_some(),
            };
            // What's kept for one that's saved here and can't be read stays.
            if !known && !remote && !self.store.may_forget(&id) {
                continue;
            }
            if !known {
                let _ = self.store.stop_awaiting(&id);
            } else {
                self.awaited.insert(id, told);
            }
        }
        let replies = self.store.awaited_replies().unwrap_or_else(|e| {
            tracing::warn!("read awaited replies: {e:#}");
            vec![]
        });
        for (id, by) in replies {
            if self.thread(&id).is_some() {
                self.awaited_by.entry(id).or_default().push(by);
            } else if self.store.may_forget(&id) {
                self.stop_awaiting_reply(&id, &by);
            }
        }
        let cut = self.store.interrupted_turns().unwrap_or_default();
        for id in cut.into_iter().map(|t| t.thread) {
            if !self.awaited.contains_key(&id) || self.told(&id) == Some(INTERRUPTED) {
                continue;
            }
            let Some((parent, report)) = self.news_of(&id, INTERRUPTED) else {
                continue;
            };
            match self.store.hold_report(&parent, &report) {
                Ok(()) => self.set_told(&id, Some(INTERRUPTED)),
                Err(e) => tracing::warn!("keep the thread's report: {e:#}"),
            }
        }
    }

    /// A turn of `id` starts. News that it was cut off is old then, if its starter hasn't heard
    /// it. After a pause it was told of, it hears that the thread carries on, once it has.
    pub(super) fn awaited_goes_on(&mut self, id: &str, cx: &mut Context<Self>) {
        match self.told(id) {
            // Only a command (`/compact`): it's as cut off as it was.
            Some(INTERRUPTED)
                if self.left_cut_off(id)
                    || self.interrupted_offer(id).is_some_and(|o| o.open()) => {}
            Some(INTERRUPTED) => {
                self.set_told(id, None);
                self.drop_news(id, INTERRUPTED);
            }
            Some(PAUSED) => {
                let id = id.to_string();
                let check = cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(CARRIES_ON_AFTER).await;
                    let _ = this.update(cx, |ws, cx| ws.carried_on(&id, cx));
                });
                self.keep(check);
            }
            Some(_) => self.set_told(id, None),
            None => {}
        }
    }

    fn carried_on(&mut self, id: &str, cx: &mut Context<Self>) {
        let state = self.thread_state(id);
        if self.told(id) != Some(PAUSED) || state == ThreadState::Paused {
            return;
        }
        self.set_told(id, None);
        // It never heard of the pause: neither is news.
        if !self.drop_news(id, PAUSED) && state == ThreadState::Working {
            self.wake_starter(id, CARRIED_ON, cx);
        }
    }

    /// Whether what `r` says of a thread still holds, as it's about to be told. How work ended
    /// always does.
    pub(super) fn still_news(&self, r: &Report) -> bool {
        // On another computer not heard from yet: nothing says it's over.
        if crate::machines::is_remote(&r.id) && self.machines.row_any(&r.id).is_none() {
            return true;
        }
        let state = || self.thread_state(&r.id);
        match r.thread.as_deref() {
            Some("waiting_for_approval") => state() == ThreadState::NeedsApproval,
            Some(INTERRUPTED) => state() == ThreadState::Interrupted,
            // One whose limit reset with nobody resuming it stopped there all the same.
            Some(PAUSED) => self.thread(&r.id).is_some() && state() != ThreadState::Working,
            Some(CARRIED_ON) => state() == ThreadState::Working,
            _ => true,
        }
    }

    /// Drop the news that `id` is in `state` if its starter hasn't heard it. Whether there was any.
    fn drop_news(&mut self, id: &str, state: &str) -> bool {
        let Some(parent) = self.thread(id).and_then(|t| t.started_by.clone()) else {
            return false;
        };
        let held = [&self.wakes, &self.parked].into_iter().any(|line| {
            line.get(&parent).is_some_and(|w| {
                w.iter()
                    .any(|r| r.id == id && r.thread.as_deref() == Some(state))
            })
        });
        if held {
            self.heard(&parent, id);
        }
        held
    }

    /// `id`'s last answer: what it said in its last turn, or why that failed.
    pub(super) fn thread_answer(&self, id: &str) -> Option<String> {
        let items = match self.live.get(id).filter(|l| l.loaded) {
            Some(l) => l.items.to_vec(),
            None => self.store.items(id).unwrap_or_default(),
        };
        match self.thread_state(id) {
            ThreadState::Failed => {
                orch::last_error(&items).or_else(|| orch::final_answer(&items, None))
            }
            _ => orch::final_answer(&items, None),
        }
    }

    /// A thread as the lineage tools describe it; with its last answer (capped, and without what
    /// looks like a secret) when `answer`.
    fn thread_json(&self, id: &str, answer: bool) -> Value {
        self.thread_json_in(id, self.thread_state(id), answer)
    }

    fn thread_json_in(&self, id: &str, state: ThreadState, answer: bool) -> Value {
        let Some(t) = self.thread(id) else {
            return json!({ "id": id, "status": "archived" });
        };
        let mut v = json!({
            "id": id,
            // Opens the thread in Trek (`deep_link`): an agent can show it to the user.
            "link": format!("trek://thread/{id}"),
            "title": t.title,
            "status": state.key(),
            "agent": t.agent.key(),
            "model": self.model_label(t),
            "effort": t.effort.as_str(),
            "access": t.hand_holding.label(),
        });
        if let Some(p) = self.project_dir(t) {
            v["project"] = json!(trek_core::paths::tildify(&p));
        }
        if let Some(w) = &t.worktree {
            v["worktree_branch"] = json!(w.branch);
        }
        if let Some(from) = &t.continued_from {
            v["continued_from"] = json!(from);
        }
        if let Some(next) = self
            .threads
            .iter()
            .find(|n| n.continued_from.as_deref() == Some(id))
        {
            v["continued_in"] = json!(next.id);
        }
        // Its history is read only for an answer that's wanted: it can be thousands of items.
        if let Some(a) = (answer && state != ThreadState::Working)
            .then(|| self.thread_answer(id))
            .flatten()
        {
            // For another thread's agent, maybe another vendor's: as its transcript
            // (`transcript_log`), and before it's cut, which could leave half a secret.
            v["answer"] = json!(orch::cap(
                &redact_secrets(&a),
                orch::RESULT_CAP,
                "Open the thread for the rest."
            ));
        }
        self.add_waits(t, state, &mut v);
        if state == ThreadState::Paused && self.limit_has_reset(id) && v.get("note").is_none() {
            v["note"] = json!(
                "Its usage limit has reset. It stays stopped until the user resumes it or you message it (send_to_thread)."
            );
        }
        if crate::machines::is_remote(id) {
            self.machine_json(id, &mut v);
        }
        v
    }

    /// Adds to `v` what holds thread `t` up: its folder gone, messages waiting.
    fn add_waits(&self, t: &Thread, state: ThreadState, v: &mut Value) {
        let waiting = self.messages_waiting(&t.id);
        if waiting > 0 {
            v["messages_waiting"] = json!(waiting);
        }
        if state != ThreadState::Working && super::worktree_missing(t) {
            v["note"] = json!(WORKTREE_GONE);
        } else if self.left_from_agents(&t.id) > 0 {
            v["note"] = json!(
                "Messages from agents wait there with no turn to go into: they go with the user's next message, when the user sends them, or with your next one."
            );
        }
    }

    /// What every row of `list_threads` says: which it is, how it stands and since when.
    fn row(&self, t: &Thread, state: ThreadState) -> Value {
        let ended = matches!(state, ThreadState::Finished | ThreadState::Failed);
        json!({
            "id": t.id,
            "title": t.title,
            "status": state.key(),
            "model": self.model_label(t),
            (if ended { "ended" } else { "since" }): trek_time::since(t.updated_at).said().as_str(),
        })
    }

    /// A thread as `list_threads` lists it: enough to pick one. `thread_status` has the rest.
    /// Never reads a history: a thread that has led others for weeks has hundreds of them.
    fn thread_row(&self, t: &Thread, state: ThreadState, caller: &str) -> Value {
        let mut v = self.row(t, state);
        if t.continued_from.as_deref() == Some(caller) {
            v["relation"] = json!("handed_off_to");
        }
        if let Some(next) = self
            .threads
            .iter()
            .find(|n| n.continued_from.as_deref() == Some(t.id.as_str()))
        {
            v["continued_in"] = json!(next.id);
        }
        let home = self.thread(caller).and_then(|c| self.project_dir(c));
        if let Some(p) = self.project_dir(t).filter(|p| home.as_ref() != Some(p)) {
            v["project"] = json!(trek_core::paths::tildify(&p));
        }
        if let Some(w) = &t.worktree {
            v["worktree_branch"] = json!(w.branch);
        }
        self.add_waits(t, state, &mut v);
        if crate::machines::is_remote(&t.id) {
            self.machine_json(&t.id, &mut v);
        }
        v
    }

    /// What `caller`'s agent has going (`list_threads`): its threads and running sub-agents, those
    /// at work first, then those waiting on the user, paused, cut off or failed lately, and the last few that
    /// finished. The others are counted, and listed when it asks (`status`, `find`, `limit`).
    /// Asked for the project's or every one's (`scope`), the threads the sidebar has, latest first;
    /// asked for the archived ones, those in their place.
    pub fn list_threads(&self, caller: &str, asked: &Value) -> Result<Value, String> {
        let others = self.settings.permissions.other_threads;
        let scope = match asked.get("scope").and_then(Value::as_str).map(str::trim) {
            None | Some("" | "mine") => Scope::Mine,
            Some("project" | "all") if others == OtherThreads::Off => {
                return Err(OTHERS_OFF.into());
            }
            Some("project") => Scope::Project,
            Some("all") if others == OtherThreads::All => Scope::All,
            Some("all") => {
                return Err("Other projects' threads are out of reach unless the user allows them in Settings › Permissions. scope project lists this one's.".into());
            }
            Some(other) => {
                return Err(format!(
                    "No scope “{other}”: mine (the default), project or all."
                ));
            }
        };
        let archived = asked.get("archived").and_then(Value::as_bool) == Some(true);
        if archived && others == OtherThreads::Off {
            return Err(OTHERS_OFF.into());
        }
        // What it has going, by how it stands; the others go by when they last moved.
        let going = scope == Scope::Mine && !archived;
        let find = (asked.get("find").and_then(Value::as_str))
            .map(str::trim)
            .filter(|f| !f.is_empty());
        let limit = (asked.get("limit").and_then(Value::as_u64))
            .map(|n| (n as usize).clamp(1, lineage::LIST_MOST));
        // `None`: what's going on now.
        let want = match asked.get("status").and_then(Value::as_str).map(str::trim) {
            _ if archived => Some(Listed::All),
            None | Some("") => (find.is_some() || !going).then_some(Listed::All),
            Some("live") => None,
            Some("all") => Some(Listed::All),
            Some("working") => Some(Listed::In(ThreadState::Working)),
            Some("waiting" | "waiting_for_approval") => {
                Some(Listed::In(ThreadState::NeedsApproval))
            }
            Some("paused") => Some(Listed::In(ThreadState::Paused)),
            Some("interrupted") => Some(Listed::In(ThreadState::Interrupted)),
            Some("failed") => Some(Listed::In(ThreadState::Failed)),
            Some("finished") => Some(Listed::In(ThreadState::Finished)),
            Some(other) => {
                return Err(format!(
                    "No status “{other}”: live (the default), working, waiting, paused, interrupted, failed, finished or all."
                ));
            }
        };

        let me = self.thread(caller);
        let own = self.started_threads(caller);
        let at_work = (own.iter())
            .filter(|t| t.started_by.as_deref() == Some(caller))
            .filter(|t| self.thread_state(&t.id) == ThreadState::Working)
            .count();
        let put_away = match archived {
            true => (self.store.archived_threads(i64::MAX as usize))
                .map_err(|e| format!("The archived threads couldn't be read: {e:#}"))?,
            false => vec![],
        };
        let listed = match going {
            true => own,
            false => (if archived { &put_away } else { &self.threads })
                .iter()
                .filter(|t| {
                    t.id != caller
                        && t.parent_id.is_none()
                        && t.side_of.is_none()
                        && !t.editor_chat
                        && !t.for_board
                        && self.thread_bot(&t.id).is_none()
                })
                .filter(|t| match scope {
                    Scope::Mine => [&t.started_by, &t.continued_from]
                        .iter()
                        .any(|l| l.as_deref() == Some(caller)),
                    Scope::Project => me.is_some_and(|me| same_project(me, t)),
                    Scope::All => true,
                })
                .collect(),
        };
        // Each with its state, those at work first and the latest first among each.
        let mut started: Vec<(ThreadState, &Thread)> = listed
            .into_iter()
            .map(|t| (self.thread_state(&t.id), t))
            .collect();
        let count = |state| started.iter().filter(|(s, _)| *s == state).count();
        let counts = match archived {
            true => json!({ "archived": started.len() }),
            false => json!({
                "working": count(ThreadState::Working),
                "waiting": count(ThreadState::NeedsApproval),
                "paused": count(ThreadState::Paused),
                "interrupted": count(ThreadState::Interrupted),
                "failed": count(ThreadState::Failed),
                "finished": count(ThreadState::Finished),
            }),
        };
        if going {
            started.extend(self.running_children(caller).into_iter().map(|t| {
                let state = match self.task_state(&t.id) {
                    TaskState::NeedsYou => ThreadState::NeedsApproval,
                    _ => ThreadState::Working,
                };
                (state, t)
            }));
        }
        // One that ended with messages still waiting in it isn't done with: it waits on the user
        // too.
        let held: HashSet<&str> = started
            .iter()
            .filter(|(s, t)| {
                matches!(
                    s,
                    ThreadState::Finished | ThreadState::Failed | ThreadState::Interrupted
                ) && self.messages_waiting(&t.id) > 0
            })
            .map(|(_, t)| t.id.as_str())
            .collect();
        started.sort_by_key(|(state, t)| {
            let place = match state {
                _ if !going => 0,
                _ if held.contains(t.id.as_str()) => 1,
                ThreadState::Working => 0,
                ThreadState::NeedsApproval => 1,
                ThreadState::Paused => 2,
                ThreadState::Interrupted => 3,
                ThreadState::Failed => 4,
                ThreadState::Finished => 5,
            };
            (place, std::cmp::Reverse((t.updated_at, t.created_at)))
        });

        let lately = trek_core::store::now_ms() - lineage::FAILED_LATELY_MS;
        let named = |t: &Thread| {
            let branch = t.worktree.as_ref().map_or("", |w| w.branch.as_str());
            find.is_none_or(|f| lineage::matches(f, &[&t.title, branch]))
        };
        let mut shown: Vec<&(ThreadState, &Thread)> = started
            .iter()
            .filter(|(_, t)| named(t))
            .filter(|(state, t)| match want {
                Some(Listed::All) => true,
                Some(Listed::In(s)) => *state == s,
                None => match state {
                    _ if held.contains(t.id.as_str()) => true,
                    ThreadState::Finished => false,
                    ThreadState::Failed | ThreadState::Interrupted => t.updated_at >= lately,
                    _ => true,
                },
            })
            .collect();
        if want.is_none() {
            // The latest to finish come after, up to the number it asked for.
            let room = limit.map_or(lineage::LIST_FINISHED, |n| n.saturating_sub(shown.len()));
            shown.extend(
                started
                    .iter()
                    .filter(|(state, t)| {
                        *state == ThreadState::Finished && !held.contains(t.id.as_str()) && named(t)
                    })
                    .take(room),
            );
        }
        let found = shown.len();
        shown.truncate(limit.unwrap_or(lineage::LIST_USUAL));
        let threads: Vec<Value> = shown
            .iter()
            .map(|(state, t)| {
                if t.parent_id.as_deref() != Some(caller) {
                    let mut v = self.thread_row(t, *state, caller);
                    if archived {
                        v["status"] = json!("archived");
                    }
                    return v;
                }
                let mut v = self.row(t, *state);
                v["sub_agent"] = json!(true);
                v
            })
            .collect();
        let listed = threads.len();

        let depth = self.lineage_depth(caller);
        let mut v = json!({
            "threads": threads,
            "counts": counts,
            // Opens one in Trek (`deep_link`): an agent can show it to the user.
            "link": "trek://thread/<id>",
            "this_thread": {
                "id": caller,
                "started_by": me.and_then(|t| t.started_by.clone()),
                "continued_from": me.and_then(|t| t.continued_from.clone()),
                "depth": depth,
                "max_depth": MAX_DEPTH,
                "can_start_threads": depth < MAX_DEPTH && me.is_some_and(|t| t.parent_id.is_none() && t.side_of.is_none()),
                "working": at_work,
                "max_working": MAX_RUNNING,
            },
        });
        // Asked for by status or words: how many more fit. Otherwise: how many there are besides.
        let rest = match want {
            Some(_) => found - listed,
            None => started.iter().filter(|(_, t)| named(t)).count() - listed,
        };
        if rest > 0 {
            v["not_listed"] = json!(rest);
            v["note"] = json!(match want {
                Some(_) if listed == lineage::LIST_MOST => "More match: narrow it with find.",
                Some(_) => "More match: raise limit, or narrow it with find.",
                None => "The others ended earlier or didn't fit: status, find or limit lists them.",
            });
        }
        // Other computers paired with Trek (`machine`); the projects of those online come with
        // this one's.
        let (machines, theirs) = self.machines_json();
        if !machines.is_empty() {
            v["machines"] = json!(machines);
        }
        if asked.get("projects").and_then(Value::as_bool) == Some(true) {
            let mut projects: Vec<Value> = self
                .workspace_projects()
                .iter()
                .map(|p| json!({ "name": p.name, "path": trek_core::paths::tildify(&p.path) }))
                .collect();
            projects.extend(theirs);
            v["projects"] = json!(projects);
        }
        Ok(v)
    }

    pub fn thread_status(&self, caller: &str, id: &str) -> Result<Value, String> {
        self.reach(caller, id)?;
        let mut v = self.thread_json(id, false);
        if v.get("messages_waiting").is_none() {
            v["messages_waiting"] = json!(self.messages_waiting(id));
        }
        if self.user_stopped(id) {
            v["stopped_by_user"] = json!(true);
        }
        match self.thread_state(id) {
            ThreadState::Working => {
                // What it's doing right now: its latest step.
                let step = self.live.get(id).and_then(|l| {
                    l.items.iter().rev().find_map(|i| match i {
                        Item::Tool {
                            id, title, detail, ..
                        } if lineage::of_row(id).is_none() => Some(format!("{title} {detail}")),
                        _ => None,
                    })
                });
                // On a machine, what its row says it does now when its transcript doesn't.
                let step = step.or_else(|| self.machine_step(id));
                if let Some(s) = step {
                    v["latest_step"] = json!(orch::preview(&redact_secrets(&s), 120));
                }
            }
            _ => {
                if let Some(a) = self.thread_answer(id) {
                    v["preview"] = json!(orch::preview(&redact_secrets(&a), orch::PREVIEW_CAP));
                }
            }
        }
        Ok(v)
    }

    pub fn read_thread(&self, caller: &str, id: &str) -> Result<Value, String> {
        self.reach(caller, id)?;
        let mut v = self.thread_json(id, true);
        // On a machine out of reach, no wait would end sooner: its note says so (`machine_json`).
        let offline = crate::machines::is_remote(id) && self.machines.reachable_row(id).is_none();
        if self.thread_state(id) == ThreadState::Working && !offline {
            v["note"] =
                json!("Still working. Call read_thread with wait true to wait for its answer.");
        }
        Ok(v)
    }

    /// Send `prompt` to thread `id` for `caller`'s agent: to a thread it started as if the user
    /// typed it there, to another in reach where it may (`may_message`) under this one's name.
    /// Never to one Trek imported, and not over a request the user hasn't answered (the message
    /// would answer it). At work, the thread gets it as `when` says (`follow_ups::When`: into the
    /// running turn, unless it asks otherwise), and the result says what became of it.
    pub fn send_to_thread(
        &mut self,
        caller: &str,
        id: &str,
        prompt: Option<&str>,
        when: Option<&str>,
        cx: &mut Context<Self>,
    ) -> Result<Value, String> {
        let t = self.reach(caller, id)?.clone();
        if t.source != ThreadSource::Trek || t.imported_title.is_some() {
            return Err("Trek imported that thread: only the user can write there.".into());
        }
        let peer = t.started_by.as_deref() != Some(caller);
        if peer {
            self.may_message(caller, &t)?;
        }
        if let Some(why) = self.carry_closed_why(id) {
            return Err(why.into());
        }
        google::check(&t.agent, t.cwd.as_deref(), Driver::SendToThread)?;
        let prompt = (prompt.map(str::trim).filter(|p| !p.is_empty()))
            .ok_or("send_to_thread needs a prompt: the message.")?;
        let when = match when {
            Some(w) => When::parse(w).ok_or_else(|| {
                format!("“{w}” isn't a way to send it. when is now, after_turn or stop_first.")
            })?,
            None => When::default(),
        };
        if peer && when == When::StopFirst {
            return Err("stop_first is only for a thread you started: another's turn may be the user's own. Send it with when now or after_turn.".into());
        }
        // Held, it would wait for good: no turn can start in a folder that isn't there.
        if super::worktree_missing(&t) {
            return Err(format!(
                "{WORKTREE_GONE} Start a new thread if there's more to do."
            ));
        }
        if self.thread_state(id) == ThreadState::NeedsApproval {
            return Err("It's waiting on the user (an approval or a question): only they can answer that. Try again once they have.".into());
        }
        self.team_gives(caller, id, !peer);
        self.team_told(caller, id, prompt);
        let from = self.sender(caller);
        let message = match peer {
            true => {
                (self.live.entry(caller.to_string()).or_default()).sent_to_peers += 1;
                self.keep_from_muse_too(caller, id, cx);
                Queued {
                    planned: self.plans(caller),
                    ..Queued::from_peer(from, prompt)
                }
            }
            false => {
                // The agent that sent it hears how this goes, as it heard of the thread's first
                // work.
                if t.notify_starter {
                    self.await_thread(id);
                }
                Queued::sent_by(from, prompt)
            }
        };
        let delivery = self.send_from_agent(id, message, when, cx);
        if peer {
            // How many it has sent is kept with what waits.
            self.keep_agents_queue();
        }
        let mut v = self.thread_json(id, false);
        v["delivery"] = json!(delivery.key());
        v["note"] = json!(match peer {
            true => format!(
                "{} Trek wakes you with its answer once the turn that takes it ends: end yours rather than poll.",
                delivery.note_to_peer()
            ),
            false => delivery.note().to_string(),
        });
        Ok(v)
    }

    /// A turn of `id` ended well, and a message that waited behind it is about to start the next.
    /// The agents whose messages it took get its answer first: the next turn's isn't to them. Not
    /// with sub-agents still at work for it: its answer is yet to come.
    pub(super) fn answer_before_next(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(peers) = self.awaited_by.get(id).cloned() else {
            return;
        };
        if self.waiting(id) || self.wakes.get(id).is_some_and(|w| !w.is_empty()) {
            return;
        }
        let state = ThreadState::Finished;
        let told = self.answer_calls(id, state, |by| peers.iter().any(|p| p == by), cx);
        self.answer_peers(id, state, false, &told, cx);
    }

    /// Calls waiting on `id` from the threads `whose` picks get its answer. Which threads those
    /// are: older news of it, still on its way there, is over too.
    fn answer_calls(
        &mut self,
        id: &str,
        state: ThreadState,
        whose: impl Fn(&str) -> bool,
        cx: &mut Context<Self>,
    ) -> HashSet<String> {
        let (mut told, mut read) = (HashSet::new(), HashSet::new());
        let waiters = self.thread_waiters.remove(id).unwrap_or_default();
        let (now, later): (Vec<_>, Vec<_>) = waiters.into_iter().partition(|(by, _)| whose(by));
        if !later.is_empty() {
            self.thread_waiters.insert(id.to_string(), later);
        }
        if now.is_empty() {
            return told;
        }
        let answer = self.thread_json_in(id, state, true);
        for (by, w) in now {
            // The user may have put the thread out of its reach since it called. (One that's gone
            // has nothing in its answer but that.)
            let here = !crate::machines::is_remote(id) && self.thread(id).is_some();
            let reply = match here.then(|| self.reach(&by, id).err()).flatten() {
                Some(why) => Err(why),
                None => Ok(answer.clone()),
            };
            let has_it = reply.is_ok();
            if w.try_send(Reply::Done(reply)).is_ok() {
                // Told that it may not read it is told: no wake-up with the answer follows.
                told.insert(by.clone());
                if has_it {
                    read.insert(by);
                }
            }
        }
        for by in &read {
            self.heard(by, id);
            self.keep_from_muse_too(id, by, cx);
        }
        told
    }

    /// The agents that wrote to `id` without having started it are woken with its answer, except
    /// those `told` in a call. None is if the user stopped it (`interrupted`).
    fn answer_peers(
        &mut self,
        id: &str,
        state: ThreadState,
        interrupted: bool,
        told: &HashSet<String>,
        cx: &mut Context<Self>,
    ) {
        for by in self.awaited_by.remove(id).unwrap_or_default() {
            let report = (!interrupted && !told.contains(&by) && self.hears_news(&by))
                .then(|| self.report_of(id, state.key()))
                .flatten();
            let Some(report) = report else {
                self.stop_awaiting_reply(id, &by);
                continue;
            };
            if let Err(e) = self.store.hold_reply(&by, &report) {
                tracing::warn!("keep the thread's reply: {e:#}");
            }
            self.keep_from_muse_too(id, &by, cx);
            self.wake(&by, report, false, cx);
        }
    }

    /// What `from` said goes to thread `to`: what isn't Muse's to know of stays so there. Not for
    /// another computer's thread, whose starter here is as it was. `to`'s own sub-agents and side
    /// chats are kept only as what's in them is: Muse has no business with those by themselves.
    pub(super) fn keep_from_muse_too(&mut self, from: &str, to: &str, cx: &mut Context<Self>) {
        let stored = || self.store.thread(from).ok().flatten();
        let kept = !crate::machines::is_remote(from)
            && (self.thread(from).cloned().or_else(stored)).is_some_and(|t| {
                let own = [&t.parent_id, &t.side_of]
                    .iter()
                    .any(|l| l.as_deref() == Some(to));
                t.kept_from_muse || (!own && self.kept_from_muse(&t))
            });
        // A bot's threads are never Muse's.
        if kept
            && self.bot_of_thread(to).is_none()
            && self.thread(to).is_some_and(|t| !t.kept_from_muse)
        {
            self.mutate_thread(to, cx, |t| t.kept_from_muse = true);
        }
    }

    /// A turn of `id` ended (`interrupted`: stopped), or it asked the user something. Unless it's
    /// still at work, calls waiting on it get its answer. Each agent that wrote there without
    /// having started it (`awaited_by`) and the one that started it, if it awaits its work
    /// (`awaited`), is woken with how it stands, as by a sub-agent's report, unless a call of its
    /// own just told it. Only the starter hears of anything short of the end.
    pub(super) fn lineage_turn_ended(
        &mut self,
        id: &str,
        interrupted: bool,
        cx: &mut Context<Self>,
    ) {
        let state = self.thread_state(id);
        if state == ThreadState::Working {
            return;
        }
        let told = self.answer_calls(id, state, |_| true, cx);
        // Its answer reached the agent in a call, or the user stopped it: no message needed.
        let finished = matches!(state, ThreadState::Finished | ThreadState::Failed);
        if finished || interrupted {
            self.answer_peers(id, state, interrupted, &told, cx);
        }
        let starter = self.thread(id).and_then(|t| t.started_by.clone());
        let heard = starter.as_ref().is_some_and(|s| told.contains(s));
        if heard || interrupted {
            if let Some(starter) = starter {
                self.heard(&starter, id);
            }
            if finished || interrupted {
                self.stop_awaiting(id);
            } else if self.at_usage_limit(id) {
                self.set_told(id, Some(PAUSED));
            } else if crate::machines::is_remote(id) && state != ThreadState::Paused {
                self.set_told(id, Some(state.key()));
            }
            return;
        }
        if !self.awaited.contains_key(id) {
            return;
        }
        match state {
            // Waiting for the connection isn't news: it goes on by itself. Nor is the same limit
            // met again.
            ThreadState::Paused => {
                if self.told(id) != Some(PAUSED) && self.at_usage_limit(id) {
                    self.wake_starter(id, PAUSED, cx);
                    self.set_told(id, Some(PAUSED));
                }
            }
            ThreadState::Finished | ThreadState::Failed | ThreadState::NeedsApproval => {
                self.wake_starter(id, state.key(), cx);
                // Done with this stretch of work: the next wake-up waits for the next
                // send_to_thread. Its report is held first, so a crash here loses nothing.
                if finished {
                    self.stop_awaiting(id);
                } else if crate::machines::is_remote(id) {
                    // Heard of again after a restart, it's news only if it has moved since.
                    self.set_told(id, Some(state.key()));
                }
            }
            // One here was told of at launch (`restore_awaited`). It's still awaited: taken up
            // again, how that goes is news too.
            ThreadState::Interrupted if crate::machines::is_remote(id) => {
                self.wake_starter(id, INTERRUPTED, cx);
                self.set_told(id, Some(INTERRUPTED));
            }
            ThreadState::Working | ThreadState::Interrupted => {}
        }
    }

    /// News of `id` for the agent that started it, being in `state` (a `ThreadState::key`, or
    /// `CARRIED_ON`), and that agent's thread. Not for a handoff's thread here (the thread it
    /// continues is done; one on another computer is followed in its place, `machine_handoffs`),
    /// nor for a starter that's gone or isn't the user's own thread.
    fn news_of(&self, id: &str, state: &str) -> Option<(String, Report)> {
        let t = self.thread(id)?;
        let parent = t.started_by.clone().filter(|_| {
            t.notify_starter && (t.continued_from.is_none() || crate::machines::is_remote(id))
        })?;
        if !self.hears_news(&parent) {
            return None;
        }
        Some((parent, self.report_of(id, state)?))
    }

    /// Whether news of other threads may wake `id`: it's a thread of the user's own, and there.
    fn hears_news(&self, id: &str) -> bool {
        self.thread(id).is_some_and(|t| {
            t.archived_at.is_none() && t.parent_id.is_none() && t.side_of.is_none()
        })
    }

    /// What there is to say of `id`, being in `state`: for another thread's agent, so without what
    /// looks like a secret, as `thread_json`'s answer.
    fn report_of(&self, id: &str, state: &str) -> Option<Report> {
        let t = self.thread(id)?;
        // A thread on another computer says which: "Opus 5.5 on Studio PC".
        let model = match self.machines.name_of(id) {
            Some(name) => format!("{} on {name}", self.model_label(t)),
            None => self.model_label(t),
        };
        Some(Report {
            id: id.to_string(),
            title: t.title.clone(),
            model,
            outcome: match self.wake_outcome(id, state) {
                Outcome::Done(text) => Outcome::Done(redact_secrets(&text)),
                Outcome::Failed(why) => Outcome::Failed(redact_secrets(&why)),
                Outcome::Cancelled => Outcome::Cancelled,
            },
            thread: Some(state.into()),
        })
    }

    /// What a thread's wake-up says of it, being in `state`.
    fn wake_outcome(&self, id: &str, state: &str) -> Outcome {
        match state {
            "failed" => Outcome::Failed(
                self.thread_answer(id)
                    .unwrap_or_else(|| "It stopped without saying why.".into()),
            ),
            "waiting_for_approval" => {
                let asked = self
                    .live
                    .get(id)
                    .and_then(|l| l.permissions.first())
                    .map(|p| {
                        if p.detail.is_empty() {
                            p.title.to_string()
                        } else {
                            format!("{}: {}", p.title, p.detail)
                        }
                    })
                    // A machine's thread whose card isn't drawn here: what its row says it asks.
                    .or_else(|| self.machines.needs_text(id).map(str::to_string));
                Outcome::Done(asked.unwrap_or_else(|| "a request".into()))
            }
            PAUSED => Outcome::Done(
                self.limit_resets_at(id)
                    .map(|at| {
                        let when = crate::time::reset_clock(at, self.now());
                        format!(", which resets {when}")
                    })
                    .unwrap_or_default(),
            ),
            CARRIED_ON => Outcome::Done(String::new()),
            INTERRUPTED => Outcome::Done(
                self.thread_answer(id)
                    .unwrap_or_else(|| "(Nothing yet.)".into()),
            ),
            _ => Outcome::Done(
                self.thread_answer(id)
                    .unwrap_or_else(|| "(It finished without saying anything.)".into()),
            ),
        }
    }

    /// When the usage limit `id` is paused at resets, if that's known.
    fn limit_resets_at(&self, id: &str) -> Option<i64> {
        match self.machines.row_any(id) {
            Some(r) => r.pause.as_ref()?.resets_at,
            None => self.pause(id)?.resets_at,
        }
    }

    /// Whether the limit `id` is paused at has reset, with nobody resuming it.
    fn limit_has_reset(&self, id: &str) -> bool {
        match self.machines.row_any(id) {
            Some(r) => r.pause.as_ref().is_some_and(|p| p.cleared),
            None => self.pause(id).is_some_and(|p| p.cleared),
        }
    }

    /// Whether `id` is paused at a usage limit, rather than waiting for the connection.
    fn at_usage_limit(&self, id: &str) -> bool {
        if self.thread_state(id) != ThreadState::Paused {
            return false;
        }
        match self.machines.row_any(id) {
            Some(r) => on_machines::at_limit(r),
            None => self.pause(id).is_some_and(|p| !p.offline),
        }
    }

    /// Wake the agent that started `id` with how it stands (`news_of`), kept in the store until it
    /// hears it.
    fn wake_starter(&mut self, id: &str, state: &str, cx: &mut Context<Self>) {
        self.wake_starter_with(id, state, None, cx);
    }

    /// `wake_starter`, telling `said` rather than what `state` does.
    pub(super) fn wake_starter_with(
        &mut self,
        id: &str,
        state: &str,
        said: Option<Outcome>,
        cx: &mut Context<Self>,
    ) {
        let away = self.machines.agents.away.remove(id);
        let Some((parent, mut report)) = self.news_of(id, state) else {
            return;
        };
        if let Some(said) = said {
            report.outcome = said;
        }
        if let Err(e) = self.store.hold_report(&parent, &report) {
            tracing::warn!("keep the thread's report: {e:#}");
        }
        self.keep_from_muse_too(id, &parent, cx);
        self.wake(&parent, report, away, cx);
    }

    /// Wake `to`'s agent with news of another thread: in line with its sub-agents' reports
    /// (`gather_wakes`). Past `MAX_PER_REQUEST` such wake-ups since the user's last message there,
    /// or while that thread waits for the user itself (a quit cut it off), or for what happened on
    /// another computer while Trek was closed here (`away`), the news is kept for after their next
    /// one, and the transcript says so.
    fn wake(&mut self, to: &str, report: Report, away: bool, cx: &mut Context<Self>) {
        // The latest news of a thread replaces any still on its way.
        for line in [&mut self.wakes, &mut self.parked] {
            if let Some(w) = line.get_mut(to) {
                w.retain(|r| r.id != report.id);
            }
        }
        let capped = self.capped(to);
        // Its offer dismissed, its transcript still promises the news for later.
        let left = self.interrupted_offer(to).is_some_and(|o| o.open())
            || self.promised_later(to)
            // It happened while Trek was closed: nothing runs by itself for that, as with what a
            // restart finds here (`restore_wakes`).
            || (away && !self.settings.general.resume_interrupted && !self.turn_running(to));
        if capped || left {
            self.parked.entry(to.to_string()).or_default().push(report);
            self.say_news_kept(to, capped, cx);
            // With nothing left to hear now, it no longer counts as at work.
            self.wakes.retain(|_, w| !w.is_empty());
            cx.notify();
            return;
        }
        self.wakes.entry(to.to_string()).or_default().push(report);
        self.gather_wakes(to, cx);
    }

    /// `id`'s agent has been woken with news of its threads as often as Trek allows since the user
    /// last wrote there: two agents that keep setting each other off stop here.
    pub(super) fn capped(&self, id: &str) -> bool {
        self.thread_wakes_since_asked(id) >= MAX_PER_REQUEST
    }

    /// Messages with news of other threads that `id`'s agent has had since the user last wrote
    /// there.
    fn thread_wakes_since_asked(&self, id: &str) -> usize {
        let items = match self.live.get(id).filter(|l| l.loaded) {
            Some(l) => l.items.to_vec(),
            None => self.store.items(id).unwrap_or_default(),
        };
        let mut n = 0;
        for i in items.iter().rev() {
            match i {
                Item::User { text, .. } if orch::is_thread_wake(text) => n += 1,
                Item::User {
                    text, aside: false, ..
                } if is_users(text) => break,
                _ => {}
            }
        }
        n
    }
}

/// Where the link in a lineage row leads, and how it reads in the transcript: the other thread's
/// title (as it is now, else as it was) and how it's doing.
pub struct LineageRow {
    pub link: Link,
    pub thread: String,
    /// It's still in Trek (not archived or deleted): the row opens it.
    pub open: bool,
    /// What the row says before `title`.
    pub label: Said,
    pub title: String,
    pub agent: Option<trek_core::AgentId>,
    /// "Working", "Finished"…; for the thread it came from, nothing.
    pub state: Option<ThreadState>,
    /// The user stopped it there.
    pub stopped: bool,
}

impl LineageRow {
    pub fn read(ws: &Workspace, row_id: &str, detail: &str) -> Option<LineageRow> {
        let (link, thread) = lineage::of_row(row_id)?;
        let t = ws.thread(thread);
        // The same thread, carried to another computer: that's what's new about it.
        let computer = detail
            .strip_prefix("on ")
            .filter(|_| link == Link::ContinuedIn && crate::machines::is_remote(thread));
        Some(LineageRow {
            link,
            thread: thread.to_string(),
            open: t.is_some(),
            label: match computer {
                Some(_) => said!("lineage-continued-on"),
                None => link.label(),
            },
            title: match (computer, t) {
                (Some(name), _) => name.to_string(),
                (None, Some(t)) => t.title.clone(),
                (None, None) => detail.to_string(),
            },
            agent: t.map(|t| t.agent.clone()),
            state: t
                .filter(|_| link.answers_a_call())
                .map(|t| ws.thread_state(&t.id)),
            stopped: ws.stopped_by_user(thread) || ws.halted(thread),
        })
    }

    /// Open its thread, from the transcript of `scope`.
    pub fn go(ws: &mut Workspace, thread: &str, from_window: bool, cx: &mut Context<Workspace>) {
        if from_window {
            ws.show_in_main(Route::Thread(thread.to_string()), cx)
        } else {
            ws.open_thread_here(thread, cx)
        }
    }
}

/// The access level of a thread an agent starts at `parent`'s: the same in its own project. In
/// another project, Supervised unless the starter has Full access: an agent whose own edits
/// outside its project ask (Auto-accept edits, Auto) would otherwise get them made there unasked
/// by a thread it started.
pub(super) fn started_level(
    parent: trek_core::HandHolding,
    elsewhere: bool,
) -> trek_core::HandHolding {
    use trek_core::HandHolding;
    if elsewhere && parent != HandHolding::FullAccess {
        HandHolding::Supervised
    } else {
        parent
    }
}

#[cfg(test)]
mod started_level_tests {
    use super::started_level;
    use trek_core::HandHolding;

    #[test]
    fn a_thread_started_in_another_project_asks_first() {
        for level in HandHolding::ALL {
            assert_eq!(started_level(level, false), level);
        }
        for level in [
            HandHolding::Supervised,
            HandHolding::AutoAcceptEdits,
            HandHolding::Auto,
        ] {
            assert_eq!(started_level(level, true), HandHolding::Supervised);
        }
        assert_eq!(
            started_level(HandHolding::FullAccess, true),
            HandHolding::FullAccess
        );
    }
}
