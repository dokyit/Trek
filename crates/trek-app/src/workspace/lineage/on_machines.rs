//! Threads an agent here starts on another computer paired with Trek (`start_thread` with
//! `machine`, `docs/MULTI-MACHINE.md`), and how it follows them there: `list_threads`,
//! `thread_status`, `read_thread` (with `wait`) and `send_to_thread` work on them as on the
//! threads it starts here, through the routes the thread view uses (the machine's rows, its
//! transcript followed quietly: the machine isn't told the user saw it). The machine starts and
//! messages them through routes of their own (`agent_thread`, `agent_send`, feature
//! `agent_threads`): an older Trek there is named, with the version it needs, and nothing goes.
//!
//! The same caps hold as here (`lineage`: depth, threads at work, threads per message of the
//! user's, wake-ups), counting both computers' threads, and the same rules: the caller's access
//! level at most (Supervised in another of the machine's projects than the copy of its own,
//! unless it has Full access; never Full access where the machine keeps it locked), plan mode
//! carried over, and what the thread asks is the user's to answer, never a message's.
//!
//! Which threads an agent started there is kept in `machines.json` (`MachineEntry::started`), with
//! whether it hears how they do (`notify`); which it still waits to hear of, and what it was last
//! told, in the store (`awaited`). One still at work there when Trek starts again here wakes it
//! when it ends; of one that ended or stopped while Trek was quit it hears once, with the user's
//! next message (`machine_agents_back`). A
//! thread one of them hands off to there is the agent's to follow too (`machine_handoffs`).
//!
//! Nothing secret goes: what agents here were given in secret is taken out of the prompt, title
//! and messages, as it is from every message here. This computer's rules that ask or refuse go
//! with a start and hold there too (`AgentThreadRequest::rules`). A turn cut off there (Trek
//! closed, or the user stopped it) reads as `interrupted`, never as finished.

use super::{ThreadState, started_level};
use crate::ipc::{Call, Reply};
use crate::machines::{self, Ending, PendingRead, Reach, StartedHere, local_id, split_id};
use crate::workspace::Workspace;
use gpui_kit::Context;
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::{Duration, Instant};
use trek_core::HandHolding;
use trek_core::google::{self, Driver};
use trek_core::lineage::{self, Link};
use trek_core::orchestrate::Outcome;
use trek_core::permission_rules::RuleAction;
use trek_core::session_secrets;
use trek_core::store::{Thread, now_ms};
use trek_remote as tr;
use trek_remote::client::ClientError;

/// How long a machine has to answer a start or a message: past it the agent is told it may have
/// gone through or not (the client itself waits for as long as the connection lasts).
const ASK_WAIT: Duration = Duration::from_secs(30);

/// How long a call waits for a thread's transcript to come from its machine before it's answered
/// with the row alone.
const READ_WAIT: Duration = Duration::from_secs(15);

/// How long after a row says a turn is over its last words have to come: a machine sends rows
/// before items (`push_remote_changes`).
const SETTLE: Duration = Duration::from_millis(800);

/// Where a thread on a machine stands, as its row says: the way `thread_state` reads one here.
/// What it asks the user (an approval, a question, a plan, a secret or a server's form) is
/// waiting on them; messages waiting to go are work on its way.
pub(crate) fn row_state(r: &tr::ThreadSummary) -> ThreadState {
    let asks = r.needs.as_ref().is_some_and(|n| {
        matches!(
            n.kind,
            tr::NeedsKind::Approval | tr::NeedsKind::Question | tr::NeedsKind::Plan
        )
    });
    if r.run_state == tr::RunState::NeedsYou || asks || r.secret.is_some() {
        return ThreadState::NeedsApproval;
    }
    if r.pause.is_some() || r.offline_wait.is_some() {
        return ThreadState::Paused;
    }
    // Not messages agents sent that a stop or a failure left there: those wait on the user.
    // A cut-off turn being taken up again there is at work.
    let resuming = r
        .cut_short
        .as_ref()
        .is_some_and(|c| c.state == tr::CutShortState::Resuming);
    if r.run_state == tr::RunState::Working
        || resuming
        || machines::waits(r)
        || (r.run_state == tr::RunState::Idle && r.queued.iter().any(|q| q.from.is_none()))
    {
        return ThreadState::Working;
    }
    if r.run_state == tr::RunState::Failed {
        return ThreadState::Failed;
    }
    ThreadState::Finished
}

/// Where a thread on a machine stands: `row_state`, with one cut off when Trek closed there told
/// from one that finished.
fn stands(r: &tr::ThreadSummary) -> ThreadState {
    match row_state(r) {
        ThreadState::Finished if cut_of(r) == Some(Cut::Closed) => ThreadState::Interrupted,
        state => state,
    }
}

/// Whether a thread on a machine is paused at a usage limit, rather than waiting for its
/// connection there.
pub(crate) fn at_limit(r: &tr::ThreadSummary) -> bool {
    row_state(r) == ThreadState::Paused && r.pause.is_some()
}

/// How a thread on a machine that isn't at work was cut off, as its row says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Cut {
    /// Trek there closed (or crashed) while it was working, and nobody has taken it up again.
    Closed,
    /// The user stopped it there (Stop), and it hasn't taken another turn.
    Stopped,
}

/// Whether thread row `r`, not at work, was cut off rather than finished.
pub(crate) fn cut_of(r: &tr::ThreadSummary) -> Option<Cut> {
    // At work, or failed (a resume that failed too): not cut off.
    if matches!(row_state(r), ThreadState::Working | ThreadState::Failed) {
        return None;
    }
    if r.cut_short.is_some() || r.cut_left {
        return Some(Cut::Closed);
    }
    r.interrupted.then_some(Cut::Stopped)
}

/// This computer's rules that ask or refuse, and those that came with `caller` from another
/// computer: they go with a start, and hold there too.
fn rules_to_send(
    own: &[trek_core::permission_rules::PermissionRule],
    brought: Vec<trek_core::permission_rules::PermissionRule>,
) -> Vec<tr::AgentRule> {
    let word = |v: serde_json::Result<Value>| {
        v.ok()
            .and_then(|v| v.as_str().map(str::to_string))
            .unwrap_or_default()
    };
    let mut out: Vec<tr::AgentRule> = vec![];
    for r in own.iter().cloned().chain(brought) {
        if r.action == RuleAction::Allow || r.is_built_in() {
            continue;
        }
        let rule = tr::AgentRule {
            kind: word(serde_json::to_value(r.kind)),
            pattern: r.pattern,
            action: word(serde_json::to_value(r.action)),
        };
        if !out.contains(&rule) {
            out.push(rule);
        }
    }
    out
}

/// "Update Trek on Studio PC: it needs Trek 0.4.84 or later to start threads for agents here.
/// Nothing was started."
fn update_trek(name: &str, what: &str, so: &str) -> String {
    format!(
        "Update Trek on {name}: it needs Trek {} or later to {what} for agents here. {so}",
        tr::AGENT_THREADS_SINCE
    )
}

/// Why nothing goes to a machine that doesn't serve `agent_threads`, for the agent.
fn not_served(m: &crate::machines::Machine, what: &str, so: &str) -> String {
    match m.pair_again() {
        Some(why) => format!("{why} {so}"),
        None => update_trek(&m.entry.name, what, so),
    }
}

/// A machine's refusal, for the agent: in its own words, or that it needs a newer Trek.
fn refused(e: &ClientError, name: &str, what: &str, so: &str) -> String {
    match e {
        ClientError::Server { code, message }
            if *code == tr::ErrorCode::BadRequest
                && (message.starts_with("Unknown message type")
                    || message.starts_with("This Mac can't")) =>
        {
            update_trek(name, what, so)
        }
        ClientError::Server { message, .. } => format!("{name} refused: {message} {so}"),
        other => format!("Couldn't reach {name}: {other}. {so}"),
    }
}

/// A start asked of a machine, until it answers.
struct Start {
    caller: String,
    /// When it was asked for.
    at: i64,
    host: String,
    name: String,
    title: String,
    notify: bool,
    /// What the agent is told besides (its access lowered there).
    note: Option<String>,
    /// The row to show until the machine's own comes.
    row: tr::ThreadSummary,
}

/// A message sent to a thread on a machine, until the machine answers.
struct Sending {
    local: String,
    host: String,
    tid: String,
    name: String,
    /// Its row's `updated_at` before the message (`AgentCalls::expecting`).
    before: i64,
    /// Whether how it does was news to its agent already.
    was_awaited: bool,
    /// What its row was awaited to pass before (`AgentCalls::expecting`), if anything was.
    was_expecting: Option<i64>,
}

/// A request's machine's answer, or (none within `ASK_WAIT`) the request, still on its way.
enum Asked {
    Answer(Result<tr::ServerMessage, ClientError>),
    Late(tokio::task::JoinHandle<Result<tr::ServerMessage, ClientError>>),
}

/// Ask `client`'s machine `msg`: its answer if it comes within `ASK_WAIT`.
async fn ask(client: Arc<tr::client::Client>, msg: tr::ClientMessage) -> Asked {
    let runtime = trek_core::runtime();
    let request = runtime.spawn(async move { client.request(msg).await });
    let waited = runtime
        .spawn(async move {
            let mut request = request;
            match tokio::time::timeout(ASK_WAIT, &mut request).await {
                Ok(done) => Asked::Answer(done.unwrap_or_else(|e| Err(gone(e)))),
                Err(_) => Asked::Late(request),
            }
        })
        .await;
    waited.unwrap_or_else(|e| Asked::Answer(Err(gone(e))))
}

/// The answer to a request that went on past `ASK_WAIT`, whenever it comes.
async fn answer_of(
    request: tokio::task::JoinHandle<Result<tr::ServerMessage, ClientError>>,
) -> Result<tr::ServerMessage, ClientError> {
    request.await.unwrap_or_else(|e| Err(gone(e)))
}

/// Whether `client` is connected now: a request made otherwise waits for the next connection.
fn connected(client: &tr::client::Client) -> bool {
    matches!(*client.state().borrow(), tr::client::State::Connected)
}

/// A request's task that ended without an answer.
fn gone(e: tokio::task::JoinError) -> ClientError {
    ClientError::Unexpected(e.to_string().into())
}

impl Workspace {
    /// The rules that ask or refuse for thread `id` here, for the computer it's carried to.
    pub(in crate::workspace) fn rules_to_carry(&self, id: &str) -> Vec<tr::AgentRule> {
        rules_to_send(
            &self.settings.permissions.rules,
            self.rules_from_machines(id),
        )
    }

    /// The rules that ask or refuse which go with a bot whose own are `own`, to a computer that
    /// runs its schedule: everything here holds for it there too.
    pub(in crate::workspace) fn bot_rules_to_carry(
        &self,
        own: &[trek_core::permission_rules::PermissionRule],
    ) -> Vec<tr::AgentRule> {
        rules_to_send(own, self.settings.permissions.rules.clone())
    }

    /// Where machine thread `id` stands: as its row last said (also while its machine is out of
    /// reach), and waiting on the user while a card of its is up here.
    pub(in crate::workspace) fn machine_thread_state(&self, id: &str) -> ThreadState {
        let Some(row) = self.machines.row_any(id) else {
            return ThreadState::Finished;
        };
        if self.live.get(id).is_some_and(|l| !l.permissions.is_empty()) {
            return ThreadState::NeedsApproval;
        }
        let state = row_state(row);
        // Started or sent a message, and no row since has said how that went (or the message
        // still waits there to go): its turn is on its way.
        if matches!(state, ThreadState::Finished | ThreadState::Failed)
            && let Some(&base) = self.machines.agents.expecting.get(id)
            && (row.updated_at <= base || row.queued.iter().any(|q| q.from.is_some()))
        {
            return ThreadState::Working;
        }
        stands(row)
    }

    /// How machine thread `id` was cut off, if it was: as its row says, or stopped from here.
    pub(crate) fn machine_cut(&self, id: &str) -> Option<Cut> {
        if self.thread_state(id) == ThreadState::Working {
            return None;
        }
        cut_of(self.machines.row_any(id)?)
    }

    /// When `t` was started, as the caps count it: for a thread on a machine, when an agent here
    /// started it (its row's times are the machine's).
    pub(super) fn started_at(&self, t: &Thread) -> i64 {
        split_id(&t.id)
            .filter(|_| machines::is_remote(&t.id))
            .and_then(|(host, tid)| self.machines.get(host)?.entry.started.get(tid))
            .map_or(t.created_at, |s| s.at)
    }

    /// Starts on machines `caller`'s agent asked for that haven't been answered yet.
    pub(super) fn starting(&self, caller: &str) -> usize {
        self.machines
            .agents
            .starting
            .get(caller)
            .copied()
            .unwrap_or(0)
    }

    /// `id`, a thread on a machine, if `caller`'s agent started it.
    pub(super) fn follows_on_machine(&self, caller: &str, id: &str) -> Result<&Thread, String> {
        let not_ours = || {
            format!(
                "This thread didn't start a thread “{id}”. Use the id start_thread returned (list_threads lists them)."
            )
        };
        let (host, tid) = split_id(id).ok_or_else(not_ours)?;
        let Some(m) = self.machines.get(host) else {
            return Err(
                "Its computer isn't paired with Trek any more, so its threads can't be followed from here."
                    .into(),
            );
        };
        if m.entry.started.get(tid).is_none_or(|s| s.by != caller) {
            return Err(not_ours());
        }
        let name = &m.entry.name;
        match self.thread(id) {
            Some(t) => Ok(t),
            // Not heard from since Trek started here: its rows come once it's back.
            None if !m.reachable() => Err(format!(
                "{name} is offline, so this thread can't be followed until it's back (list_threads says which computers are online)."
            )),
            None => Err(format!("That thread was archived or deleted on {name}.")),
        }
    }

    /// Whether `id` is a thread on a machine that an agent here started.
    pub(super) fn agent_started_there(&self, id: &str) -> bool {
        split_id(id).is_some_and(|(host, tid)| {
            self.machines
                .get(host)
                .is_some_and(|m| m.entry.started.contains_key(tid))
        })
    }

    /// A paired machine by its id or name.
    fn find_machine(&self, want: &str) -> Result<&machines::Machine, String> {
        let list = &self.machines.list;
        let want = want.trim();
        list.iter()
            .find(|m| m.id() == want)
            .or_else(|| list.iter().find(|m| m.entry.name.eq_ignore_ascii_case(want)))
            .ok_or_else(|| {
                if list.is_empty() {
                    "No other computer is paired with Trek: the user pairs one in Settings › Phone & Machines.".to_string()
                } else {
                    let names: Vec<&str> = list.iter().map(|m| m.entry.name.as_str()).collect();
                    format!(
                        "No computer “{want}” is paired with Trek. These are: {}.",
                        names.join(", ")
                    )
                }
            })
    }

    /// `start_thread` with `machine`: checked here, then asked of the machine. Its answer comes
    /// once the machine's does (`None`).
    pub(super) fn start_on_machine_for(
        &mut self,
        call: &Call,
        machine: &str,
        cx: &mut Context<Self>,
    ) -> Option<Result<Value, String>> {
        let (start, client, req) = match self.machine_start(&call.thread, &call.params, machine) {
            Ok(planned) => planned,
            Err(e) => return Some(Err(e)),
        };
        *(self.machines.agents.starting)
            .entry(start.caller.clone())
            .or_default() += 1;
        let reply = call.reply.clone();
        cx.spawn(async move |this, cx| {
            let request = match ask(client, tr::ClientMessage::AgentThread(req)).await {
                Asked::Answer(answer) => {
                    let _ = this.update(cx, |ws, cx| {
                        let result = ws.machine_answered_start(start, answer, cx);
                        let _ = reply.try_send(Reply::Done(result));
                    });
                    return;
                }
                Asked::Late(request) => request,
            };
            // Told now; the start still counts, and is the agent's to follow if it comes.
            let _ = reply.try_send(Reply::Done(Err(format!(
                "{} didn't answer within {} s. If it starts the thread, list_threads lists it then: check there before starting it again.",
                start.name,
                ASK_WAIT.as_secs()
            ))));
            let answer = answer_of(request).await;
            let _ = this.update(cx, |ws, cx| {
                let _ = ws.machine_answered_start(start, answer, cx);
            });
        })
        .detach();
        None
    }

    /// The machine answered a start: what the agent is told.
    fn machine_answered_start(
        &mut self,
        start: Start,
        answer: Result<tr::ServerMessage, ClientError>,
        cx: &mut Context<Self>,
    ) -> Result<Value, String> {
        if let Some(n) = self.machines.agents.starting.get_mut(&start.caller) {
            *n = n.saturating_sub(1);
            if *n == 0 {
                self.machines.agents.starting.remove(&start.caller);
            }
        }
        let name = start.name.clone();
        let nothing = "Nothing was started.";
        match answer {
            // Forgotten here before it answered: there's nothing here to follow it by.
            Ok(tr::ServerMessage::Ack { .. }) if self.machines.get(&start.host).is_none() => {
                Err(format!(
                    "{name} was unpaired from Trek before it answered: the thread may have started there, but it can't be followed from here."
                ))
            }
            Ok(tr::ServerMessage::Ack {
                thread_id: Some(tid),
                ..
            }) => Ok(self.started_on_machine(start, &tid, cx)),
            Ok(_) => Err(format!("{name} didn't start the thread. {nothing}")),
            Err(ClientError::Disconnected) => Err(format!(
                "The connection to {name} dropped before it answered, so the thread may have started there or not: if it did, it's in the user's sidebar under {name}, but you can't follow it. Check with the user before starting it again."
            )),
            Err(e) => Err(refused(&e, &name, "start threads", nothing)),
        }
    }

    /// What `start_thread` with `machine` asks of the machine, if `caller`'s agent may start a
    /// thread there now.
    fn machine_start(
        &self,
        caller: &str,
        params: &Value,
        machine: &str,
    ) -> Result<(Start, Arc<tr::client::Client>, tr::AgentThreadRequest), String> {
        let parent = self.start_caps(caller)?;
        // Another computer couldn't keep it to the safest access, as Muse's threads are kept here,
        // nor ask about each secret as work Muse set going does here.
        if (parent.from_muse && !parent.muse_allowed) || self.secret_muse_behind(caller) {
            return Err(
                "Muse had a say in this thread, so it can't start threads on another computer."
                    .into(),
            );
        }
        let text = |k: &str| {
            params
                .get(k)
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
        };
        // What agents here were given in secret stays here, as it stays out of every message.
        let secrets = session_secrets::known();
        let clean = |t: &str| session_secrets::scrub(t, &secrets).into_owned();
        let prompt = text("prompt")
            .map(clean)
            .ok_or("start_thread needs a prompt: the thread's whole task, complete on its own.")?;
        let prompt = prompt.as_str();
        let title = text("title").map(|t| clean(t).chars().take(80).collect::<String>());
        let notify = params.get("notify").and_then(Value::as_bool) != Some(false);
        if notify {
            google::check(&parent.agent, parent.cwd.as_deref(), Driver::Orchestrator)?;
        }
        let m = self.find_machine(machine)?;
        let (host, name) = (m.id().to_string(), m.entry.name.clone());
        if self.machine_unavailable_why(&host).is_some() {
            self.look_for_machine(&host);
            return Err(format!(
                "{name} is offline, so nothing was started there. Try again once it's back: list_threads says which computers are online."
            ));
        }
        if !m.entry.paired.serves(tr::feature::AGENT_THREADS) {
            return Err(not_served(m, "start threads", "Nothing was started."));
        }
        // Between connections the client would hold the request, and send it whenever it's back.
        let Some(client) = m.client.clone().filter(|c| connected(c)) else {
            return Err(format!(
                "{name} isn't connected, so nothing was started there. Try again once it's back: list_threads says which computers are online."
            ));
        };
        // Its copy of this thread's project (where its agent works), and whether that's the one:
        // one Trek copied there is; one of the same name may be another project altogether.
        let folder = self.draft_folder(&parent);
        let own = folder.as_deref().and_then(|path| {
            let here = self.project_name(path);
            m.project_for(path, &here).map(|id| (id, here))
        });
        let copy = folder.as_deref().and_then(|path| m.copied_there(path));
        let listed = |id: &str| m.projects.iter().find(|p| p.id == id);
        let (project_id, project_name, repo) = match text("project") {
            Some(want) => {
                let found = m
                    .projects
                    .iter()
                    .find(|p| p.id == want || p.name.eq_ignore_ascii_case(want))
                    .map(|p| (p.id.clone(), p.name.clone(), p.is_repo))
                    .or_else(|| {
                        // One of this computer's projects, by the name or folder it goes by here.
                        let path = self.find_project(want).ok()?;
                        let here = self.project_name(&path);
                        let id = m.project_for(&path, &here)?;
                        Some(match listed(&id) {
                            Some(p) => (p.id.clone(), p.name.clone(), p.is_repo),
                            // Cloned there by Trek, and not in its list yet.
                            None => (id, here, true),
                        })
                    });
                found.ok_or_else(|| {
                    let names: Vec<&str> = m.projects.iter().map(|p| p.name.as_str()).collect();
                    format!(
                        "{name} has no project “{want}”. Its projects: {}. The user adds one there with “Add to another machine…” on the project.",
                        if names.is_empty() { "none yet".to_string() } else { names.join(", ") }
                    )
                })?
            }
            None => match (&own, self.draft_folder(&parent)) {
                (Some((id, here)), _) => match listed(id) {
                    Some(p) => (p.id.clone(), p.name.clone(), p.is_repo),
                    None => (id.clone(), here.clone(), true),
                },
                (None, Some(path)) => {
                    return Err(format!(
                        "{name} has no copy of this thread's project ({}). Name one of its projects in project (list_threads with projects lists them), or the user adds this one there with “Add to another machine…”.",
                        self.project_name(&path)
                    ));
                }
                // This thread is in no project: neither is the new one (its own folder there).
                (None, None) => (String::new(), String::new(), false),
            },
        };
        let worktree = params.get("worktree").and_then(Value::as_bool) == Some(true);
        if worktree && (project_id.is_empty() || !repo) {
            let what = if project_id.is_empty() {
                "A thread in no project".to_string()
            } else {
                format!("{project_name} on {name}")
            };
            return Err(format!(
                "{what} isn't a git repository, so there's no worktree to make: start it without worktree."
            ));
        }
        // The agent and model there: as asked, else this thread's when the machine has them.
        let agent = match text("agent") {
            Some(want) => {
                let lower = want.to_lowercase();
                m.agents
                    .iter()
                    .find(|a| {
                        let key = a.key.to_lowercase();
                        key == lower
                            || a.name.to_lowercase() == lower
                            || key.split_once(':').is_some_and(|(_, id)| id == lower)
                            || (lower == "claude" && a.key == trek_core::AgentId::ClaudeCode.key())
                    })
                    .ok_or_else(|| {
                        let keys: Vec<&str> = m.agents.iter().map(|a| a.key.as_str()).collect();
                        format!(
                            "{name} can't run “{want}”. These it can: {}.",
                            keys.join(", ")
                        )
                    })?
            }
            None => m
                .agents
                .iter()
                .find(|a| a.key == parent.agent.key())
                .or_else(|| m.agents.first())
                .ok_or_else(|| format!("{name} has no agent set up, so nothing was started."))?,
        };
        let model = match text("model") {
            Some(want) if agent.models.is_empty() => Some(want.to_string()),
            Some(want) => Some(
                agent
                    .models
                    .iter()
                    .find(|o| {
                        crate::composer::same_model(want, &o.id)
                            || o.id.eq_ignore_ascii_case(want)
                            || o.label.eq_ignore_ascii_case(want)
                    })
                    .map(|o| o.id.clone())
                    .ok_or_else(|| {
                        let list: Vec<String> = agent
                            .models
                            .iter()
                            .map(|o| format!("{} ({})", o.id, o.label))
                            .collect();
                        format!(
                            "{} on {name} has no model “{want}”. Its models: {}.",
                            agent.name,
                            list.join(", ")
                        )
                    })?,
            ),
            None => parent
                .model
                .clone()
                .filter(|_| agent.key == parent.agent.key())
                .filter(|id| {
                    agent
                        .models
                        .iter()
                        .any(|o| crate::composer::same_model(id, &o.id))
                })
                .or_else(|| agent.default_model.clone()),
        };
        let effort = match text("effort") {
            None => parent.effort,
            Some(e) => trek_core::Effort::parse(e).ok_or_else(|| {
                format!("effort is one of off, minimal, low, medium, high, xhigh, max; not “{e}”.")
            })?,
        };
        // Never more access than this thread has: in another of the machine's projects than the
        // copy Trek made of its own, asking first unless it has Full access (`started_level`);
        // and never Full access where the machine keeps it locked.
        let elsewhere = match (&copy, folder.is_some()) {
            (Some(id), _) => *id != project_id,
            // One of the same name: Trek can't tell it's this project.
            (None, true) => true,
            // This thread is in no project: any project there is another.
            (None, false) => !project_id.is_empty(),
        };
        let mut access = started_level(parent.hand_holding, elsewhere);
        let mut notes: Vec<String> = vec![];
        let same_name = copy.is_none() && own.as_ref().is_some_and(|(id, _)| *id == project_id);
        if same_name && access != parent.hand_holding {
            notes.push(format!(
                "Trek didn't copy this project to {name}, so it can't tell {project_name} there is the same one: the thread runs with {} there.",
                access.label()
            ));
        }
        if access == HandHolding::FullAccess && !m.full_access {
            access = HandHolding::Auto;
            notes.push(format!(
                "Full access is locked on {name}, so it runs with {} there.",
                HandHolding::Auto.label()
            ));
        }
        let note = (!notes.is_empty()).then(|| notes.join(" "));
        let plan = self.live.get(caller).is_some_and(|l| l.plan);
        let shown = title
            .clone()
            .unwrap_or_else(|| trek_core::import_title(prompt));
        let agent_ref =
            tr::AgentRef::new(agent.key.clone(), agent.name.clone(), agent.logo.as_deref());
        let row = tr::ThreadSummary {
            title: shown.clone(),
            project: tr::ProjectRef {
                id: project_id.clone(),
                name: project_name.clone(),
                ..Default::default()
            },
            agent: agent_ref,
            model: model.clone(),
            effort: Some(effort.as_str().to_string()),
            access: Some(machines::access_of(access)),
            run_state: tr::RunState::Working,
            section: tr::Section::Working,
            updated_at: now_ms(),
            working_since: Some(now_ms()),
            ..Default::default()
        };
        let req = tr::AgentThreadRequest {
            thread: tr::NewThreadRequest {
                project_id,
                agent: agent.key.clone(),
                model,
                text: prompt.to_string(),
                worktree,
                effort: Some(effort.as_str().to_string()),
                access: Some(machines::access_of(access)),
                plan,
                fast: false,
                images: vec![],
                files: vec![],
                study: None,
            },
            title: title.clone(),
            from: tr::AgentFrom {
                thread: caller.to_string(),
                title: clean(&parent.title),
                computer: machines::this_name(),
                // The chain goes on there, under the same cap (`start_caps` checked this end).
                depth: u32::try_from(self.lineage_depth(caller) + 1).unwrap_or(u32::MAX),
            },
            rules: rules_to_send(
                &self.settings.permissions.rules,
                self.rules_from_machines(caller),
            ),
        };
        let start = Start {
            caller: caller.to_string(),
            at: self.now(),
            host,
            name,
            title: shown,
            notify,
            note,
            row,
        };
        Ok((start, client, req))
    }

    /// The machine started the thread (its id there `tid`): it's the agent's to follow from now.
    fn started_on_machine(&mut self, start: Start, tid: &str, cx: &mut Context<Self>) -> Value {
        let local = local_id(&start.host, tid);
        if let Some(m) = self.machines.get_mut(&start.host) {
            m.note_started(
                tid,
                StartedHere {
                    by: start.caller.clone(),
                    notify: start.notify,
                    at: now_ms(),
                },
            );
            m.expect_row(tr::ThreadSummary {
                id: tid.to_string(),
                ..start.row
            });
        }
        self.machines.save();
        self.threads_gen += 1;
        // Stopped with everyone on its job while it was on its way there.
        let stopped = self.team_stopped_since(&start.caller, start.at);
        if !stopped {
            self.team_grows(&start.caller);
        }
        self.team_joins(&start.caller, &local);
        self.push_row(
            &start.caller,
            lineage::row(Link::Started, &local, &start.title),
            cx,
        );
        if start.notify {
            self.await_thread(&local);
        }
        // Any row of it since the start counts: the first that isn't at work ends its turn.
        self.machines
            .agents
            .expecting
            .insert(local.clone(), i64::MIN);
        self.follow_machine_thread_quietly(&local, cx);
        // Its row may have come before this answer.
        self.machine_rows_moved(&start.host, vec![(tid.to_string(), None)], cx);
        if stopped {
            self.stop_awaiting(&local);
            self.stop_member(&local, cx);
        }
        self.team_there(&start.host, None, cx);
        let mut v = self.thread_json(&local, false);
        let mut note = format!(
            "It's in the user's sidebar under {} and runs there on its own. Follow it with thread_status or read_thread (wait true to wait for it); send it more with send_to_thread.",
            start.name
        );
        if let Some(more) = start.note {
            note = format!("{note} {more}");
        }
        v["note"] = json!(note);
        cx.notify();
        v
    }

    /// `thread_status` or `read_thread` (`full`) on a thread on a machine: answered once its
    /// transcript is here (followed quietly, if it wasn't), or with its row alone if that doesn't
    /// come soon, or the machine can't be reached.
    pub(super) fn machine_read(
        &mut self,
        call: &Call,
        id: &str,
        full: bool,
        cx: &mut Context<Self>,
    ) -> Option<Result<Value, String>> {
        let caller = call.thread.as_str();
        if let Err(e) = self.reach(caller, id) {
            return Some(Err(e));
        }
        let reachable = self.machines.reachable_row(id).is_some();
        if reachable && !self.machine_transcript_here(id) {
            self.follow_machine_thread_quietly(id, cx);
            self.machines.agents.reads.push(PendingRead {
                id: id.to_string(),
                caller: caller.to_string(),
                full,
                reply: call.reply.clone(),
                since: Instant::now(),
            });
            let id = id.to_string();
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(READ_WAIT).await;
                // This call, and any of the thread's that waited longer (not later ones).
                let _ = this.update(cx, |ws, cx| {
                    let now = Instant::now();
                    ws.answer_machine_reads(|r| r.id == id && r.since + READ_WAIT <= now, cx)
                });
            })
            .detach();
            return None;
        }
        if let Some((host, _)) = split_id(id) {
            self.look_for_machine(host);
        }
        Some(self.machine_read_now(caller, id, full))
    }

    fn machine_read_now(&mut self, caller: &str, id: &str, full: bool) -> Result<Value, String> {
        if !full {
            return self.thread_status(caller, id);
        }
        let read = self.read_thread(caller, id);
        if read.is_ok() && self.thread_state(id) != ThreadState::Working {
            self.heard(caller, id);
        }
        read
    }

    /// Whether machine thread `id`'s transcript has come.
    fn machine_transcript_here(&self, id: &str) -> bool {
        split_id(id).is_some_and(|(host, tid)| {
            self.machines
                .get(host)
                .is_some_and(|m| m.transcript_here(tid))
        })
    }

    /// Answer the reads waiting on a transcript that `which` picks.
    fn answer_machine_reads(
        &mut self,
        which: impl Fn(&PendingRead) -> bool,
        cx: &mut Context<Self>,
    ) {
        let reads = std::mem::take(&mut self.machines.agents.reads);
        let (now, later): (Vec<_>, Vec<_>) = reads.into_iter().partition(|r| which(r));
        self.machines.agents.reads = later;
        for r in now {
            if !r.reply.is_closed() {
                let answer = self.machine_read_now(&r.caller, &r.id, r.full);
                let _ = r.reply.try_send(Reply::Done(answer));
            }
            self.machine_thread_told(&r.id, cx);
        }
    }

    /// `send_to_thread` to a thread on a machine: checked here, then sent to the machine
    /// (`agent_send`), which takes it as its own agents' messages are taken. Its answer comes
    /// once the machine's does (`None`).
    pub(super) fn send_on_machine_for(
        &mut self,
        call: &Call,
        id: &str,
        prompt: Option<&str>,
        when: Option<&str>,
        cx: &mut Context<Self>,
    ) -> Option<Result<Value, String>> {
        let caller = call.thread.clone();
        let t = match self.reach(&caller, id) {
            Ok(t) => t.clone(),
            Err(e) => return Some(Err(e)),
        };
        let Some(prompt) = prompt.map(str::trim).filter(|p| !p.is_empty()) else {
            return Some(Err("send_to_thread needs a prompt: the message.".into()));
        };
        // As for a start (`machine_start`): Muse's words don't go to another computer.
        let muse = self
            .thread(&caller)
            .is_some_and(|p| p.from_muse && !p.muse_allowed);
        if muse || self.secret_muse_behind(&caller) {
            return Some(Err(
                "Muse had a say in this thread, so it can't send messages to a thread on another computer."
                    .into(),
            ));
        }
        // What agents here were given in secret stays here (`deliver` does the same).
        let secrets = session_secrets::known();
        let clean = |t: &str| session_secrets::scrub(t, &secrets).into_owned();
        let prompt = clean(prompt);
        let when = match when {
            None | Some("now") => tr::AgentWhen::Now,
            Some("after_turn") => tr::AgentWhen::AfterTurn,
            Some("stop_first") => tr::AgentWhen::StopFirst,
            Some(w) => {
                return Some(Err(format!(
                    "“{w}” isn't a way to send it. when is now, after_turn or stop_first."
                )));
            }
        };
        if self.thread_state(id) == ThreadState::NeedsApproval {
            return Some(Err("It's waiting on the user (an approval or a question): only they can answer that. Try again once they have.".into()));
        }
        let Some((host, tid)) = split_id(id).map(|(h, t)| (h.to_string(), t.to_string())) else {
            return Some(Err("That isn't a thread on another computer.".into()));
        };
        let Some(m) = self.machines.get(&host) else {
            return Some(Err("Its computer isn't paired with Trek any more.".into()));
        };
        let name = m.entry.name.clone();
        if self.machine_unavailable_why(&host).is_some() {
            self.look_for_machine(&host);
            return Some(Err(format!(
                "{name} is offline, so the message wasn't sent. Try again once it's back (list_threads says which computers are online)."
            )));
        }
        if !m.entry.paired.serves(tr::feature::AGENT_THREADS) {
            return Some(Err(not_served(
                m,
                "take messages",
                "The message wasn't sent.",
            )));
        }
        let Some(client) = m.client.clone().filter(|c| connected(c)) else {
            return Some(Err(format!(
                "{name} isn't connected, so the message wasn't sent. Try again once it's back (list_threads says which computers are online)."
            )));
        };
        // Its row before the message: one since (newer) that isn't at work ends the turn the
        // message starts (or joins).
        let before = m.row_of(&tid).map_or(i64::MIN, |r| r.updated_at);
        self.team_gives(&caller, id, true);
        let parent_title = self
            .thread(&caller)
            .map(|p| clean(&p.title))
            .unwrap_or_default();
        let req = tr::AgentSendRequest {
            thread_id: tid.clone(),
            text: prompt,
            from: tr::AgentFrom {
                thread: caller.clone(),
                title: parent_title,
                computer: machines::this_name(),
                depth: 0,
            },
            when,
        };
        // The agent hears how this goes, as it heard of the thread's first work: awaited before
        // the message goes, in case the turn is over before the machine's answer comes.
        let was_awaited = self.awaited.contains_key(id);
        if t.notify_starter {
            // In the store once it's taken: one that never went would leave its last end to be
            // told of again.
            self.awaited.entry(id.to_string()).or_insert(None);
        }
        // At work from now, as far as the agent asks, until a row since says how it went.
        let was_expecting = (self.machines.agents.expecting).insert(id.to_string(), before);
        let reply = call.reply.clone();
        let sending = Sending {
            local: id.to_string(),
            host,
            tid,
            name,
            before,
            was_awaited,
            was_expecting,
        };
        cx.spawn(async move |this, cx| {
            let request = match ask(client, tr::ClientMessage::AgentSend(req)).await {
                Asked::Answer(answer) => {
                    let _ = this.update(cx, |ws, cx| {
                        let result = ws.machine_answered_send(sending, answer, cx);
                        let _ = reply.try_send(Reply::Done(result));
                    });
                    return;
                }
                Asked::Late(request) => request,
            };
            let _ = reply.try_send(Reply::Done(Err(format!(
                "{} didn't answer within {} s, so the message may have gone or not. Check with thread_status before sending it again.",
                sending.name,
                ASK_WAIT.as_secs()
            ))));
            let answer = answer_of(request).await;
            let _ = this.update(cx, |ws, cx| {
                let _ = ws.machine_answered_send(sending, answer, cx);
            });
        })
        .detach();
        None
    }

    /// The machine answered a message: what the agent is told.
    fn machine_answered_send(
        &mut self,
        sending: Sending,
        answer: Result<tr::ServerMessage, ClientError>,
        cx: &mut Context<Self>,
    ) -> Result<Value, String> {
        let Sending {
            local,
            host,
            tid,
            name,
            before,
            was_awaited,
            was_expecting,
        } = sending;
        let not_sent = "The message wasn't sent.";
        // Not taken (or not known to be): its rows say how it goes from here.
        let unexpect = |ws: &mut Self| {
            let expecting = &mut ws.machines.agents.expecting;
            match was_expecting {
                Some(b) => expecting.insert(local.clone(), b),
                None => expecting.remove(&local),
            };
        };
        let result = match answer {
            Ok(tr::ServerMessage::AgentSent(sent)) => {
                // Parked there until the user deals with a stop: no turn is on its way.
                if sent.delivery == "waits_for_user" {
                    unexpect(self);
                } else {
                    self.machines.agents.expecting.insert(local.clone(), before);
                }
                // Taken: awaited over a restart too. Waiting there for the user, how it stood
                // before is no news then.
                if self.awaited.contains_key(&local) {
                    self.await_thread(&local);
                    let state = self.thread_state(&local);
                    if state != ThreadState::Working {
                        self.set_told(&local, Some(state.key()));
                    }
                }
                self.machine_rows_moved(&host, vec![(tid, None)], cx);
                let mut v = self.thread_json(&local, false);
                v["delivery"] = json!(sent.delivery);
                if !sent.note.is_empty() {
                    v["note"] = json!(sent.note);
                }
                return Ok(v);
            }
            // It may have gone: how it goes is still news. A row since that settled says it did;
            // the machine's next snapshot with none says it didn't (`machine_sends_settled`).
            Err(ClientError::Disconnected) => {
                self.machines.agents.expecting.insert(local.clone(), before);
                self.machines.agents.unsure.insert(local.clone());
                return Err(format!(
                    "The connection to {name} dropped before it answered, so the message may have gone or not. Check with thread_status before sending it again."
                ));
            }
            Ok(_) => Err(format!("{name} didn't take the message. {not_sent}")),
            Err(e) => Err(refused(&e, &name, "take messages", not_sent)),
        };
        unexpect(self);
        if !was_awaited {
            self.stop_awaiting(&local);
        }
        result
    }

    /// What `thread_json` says of a thread on a machine besides: which, whether it can be reached
    /// now, and what its row says that this computer can't know.
    pub(super) fn machine_json(&self, id: &str, v: &mut Value) {
        let Some((host, tid)) = split_id(id) else {
            return;
        };
        let Some(m) = self.machines.get(host) else {
            return;
        };
        let online = m.reachable();
        v["machine"] = json!(m.entry.name);
        v["machine_online"] = json!(online);
        let Some(row) = m.row_of(tid) else {
            return;
        };
        if !row.project.name.is_empty() {
            v["project"] = json!(row.project.name);
        }
        if let Some(model) = row.model_label.clone().or_else(|| row.model.clone()) {
            v["model"] = json!(model);
        }
        if row.worktree
            && let Some(branch) = &row.branch
        {
            v["worktree_branch"] = json!(branch);
        }
        if !row.queued.is_empty() {
            v["messages_waiting"] = json!(row.queued.len());
        }
        // Handed off there: the thread its work went on in, or came from.
        let tracked = |t: &str| m.entry.started.contains_key(t);
        if let Some(from) = row.continued_from.as_deref().filter(|t| tracked(t)) {
            v["continued_from"] = json!(local_id(host, from));
        }
        if let Some(next) = m
            .rows
            .iter()
            .find(|r| r.continued_from.as_deref() == Some(tid) && tracked(&r.id))
        {
            v["continued_in"] = json!(local_id(host, &next.id));
        }
        match self.machine_cut(id) {
            Some(Cut::Closed) => {
                v["status"] = json!("interrupted");
                v["note"] = json!(format!(
                    "Trek on {} closed while it was working, so its turn was cut off. The user can carry it on from the thread there.",
                    m.entry.name
                ));
            }
            Some(Cut::Stopped) => {
                v["status"] = json!("interrupted");
                v["note"] = json!("The user stopped it before it finished.");
            }
            None => {}
        }
        if !online {
            v["note"] = json!(format!(
                "{0} is offline: this is the thread as it was when last heard from. It may be working there still. Ask again once {0} is back (list_threads says which computers are online).",
                m.entry.name
            ));
        }
    }

    /// What machine thread `id` is doing now, as its row says ("Running the tests").
    pub(in crate::workspace) fn machine_step(&self, id: &str) -> Option<String> {
        let row = self.machines.row_any(id)?;
        row.step.clone().or_else(|| row.activity.clone())
    }

    /// The paired machines and their projects, for `list_threads`: each machine, whether it can
    /// be reached and start threads for agents here; the projects of those online.
    pub(super) fn machines_json(&self) -> (Vec<Value>, Vec<Value>) {
        let mut machines = vec![];
        let mut projects = vec![];
        for m in &self.machines.list {
            let online = m.reachable();
            let serves = m.entry.paired.serves(tr::feature::AGENT_THREADS);
            let mut v = json!({
                "name": m.entry.name,
                "id": m.id(),
                "online": online,
                "starts_threads": online && serves,
            });
            if !serves {
                v["note"] = json!(match m.pair_again() {
                    Some(why) => why.to_string(),
                    None => format!(
                        "Needs Trek {} or later to start threads for agents here.",
                        tr::AGENT_THREADS_SINCE
                    ),
                });
            }
            machines.push(v);
            if online {
                projects.extend(
                    m.projects.iter().map(
                        |p| json!({ "name": p.name, "machine": m.entry.name, "git": p.is_repo }),
                    ),
                );
            }
        }
        (machines, projects)
    }

    /// Rows of threads agents here started on machine `host` came (`before`: each as it was,
    /// `None` if there was none): a turn that's over, or a thread that now waits on the user, is
    /// told of once what it said has come too (`machine_agents_heard`).
    pub(crate) fn machine_rows_moved(
        &mut self,
        host: &str,
        before: Vec<(String, Option<tr::ThreadSummary>)>,
        cx: &mut Context<Self>,
    ) {
        let Some(m) = self.machines.get(host) else {
            return;
        };
        let name = m.entry.name.clone();
        // Each: its id here, its state, time, whether an agent's message waits in it now and
        // whether the user stopped it there (`None`: no row any more), and its state before.
        type Now = (ThreadState, i64, bool, bool);
        let rows: Vec<(String, Option<Now>, Option<ThreadState>)> = before
            .into_iter()
            .map(|(tid, was)| {
                let now = m.row_of(&tid).map(|r| {
                    let agents = r.queued.iter().any(|q| q.from.is_some());
                    let stopped = cut_of(r) == Some(Cut::Stopped);
                    (row_state(r), r.updated_at, agents, stopped)
                });
                (local_id(host, &tid), now, was.as_ref().map(row_state))
            })
            .collect();
        // Each with whether the user stopped it (there, or from here).
        let mut ended: Vec<(String, bool)> = vec![];
        let mut gone: Vec<String> = vec![];
        for (local, now, was) in rows {
            let Some((state, updated_at, held, stopped)) = now else {
                // Archived or deleted there.
                if was.is_some() {
                    gone.push(local);
                }
                continue;
            };
            let expected = self.machines.agents.expecting.get(&local).copied();
            let fresh = expected.is_some_and(|b| updated_at > b);
            let moved = was.is_some_and(|w| w != state);
            if state == ThreadState::Working {
                if (fresh || moved) && self.awaited.contains_key(&local) {
                    self.await_thread(&local);
                }
                if fresh {
                    // At work since the message: its end comes as a row like any.
                    self.machines.agents.expecting.remove(&local);
                }
                if moved {
                    // A new turn: a stop asked before isn't this one's.
                    self.machines.agents.stopped_here.remove(&local);
                    self.awaited_goes_on(&local, cx);
                }
                continue;
            }
            // The agent's message waits there to go (its history being read, its agent being
            // updated): the turn it starts is still to come.
            if held && expected.is_some() {
                continue;
            }
            if moved || fresh {
                ended.push((local, stopped));
            }
        }
        for local in gone {
            self.machines.agents.expecting.remove(&local);
            self.stop_awaiting(&local);
            if let Some(waiters) = self.thread_waiters.remove(&local) {
                let why = format!("That thread was archived or deleted on {name}.");
                for (_, w) in waiters {
                    let _ = w.try_send(Reply::Done(Err(why.clone())));
                }
            }
        }
        if ended.is_empty() {
            return;
        }
        let due = Instant::now() + SETTLE;
        for (local, stopped_there) in ended {
            self.machines.agents.expecting.remove(&local);
            // Stopped by the user, here or there: no news to the agent, as a stop here isn't.
            let interrupted = self.machines.agents.stopped_here.remove(&local) | stopped_there;
            let e = (self.machines.agents.ending)
                .entry(local.clone())
                .or_insert(Ending {
                    interrupted: false,
                    due,
                });
            e.interrupted |= interrupted;
            e.due = due;
            // What it said comes with its transcript.
            self.follow_machine_thread_quietly(&local, cx);
        }
        let host = host.to_string();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SETTLE).await;
            let _ = this.update(cx, |ws, cx| ws.machine_agents_heard(&host, cx));
            // Its transcript never came: told of with what there is.
            cx.background_executor().timer(READ_WAIT).await;
            let _ = this.update(cx, |ws, cx| ws.machine_agents_heard(&host, cx));
        })
        .detach();
    }

    /// Machine `host` sent something: calls waiting on a transcript of its that's here now are
    /// answered, and turns over there whose last words are in (or that waited long enough) are
    /// told of as a turn here is (`lineage_turn_ended`).
    pub(crate) fn machine_agents_heard(&mut self, host: &str, cx: &mut Context<Self>) {
        let on_host = |id: &str| split_id(id).is_some_and(|(h, _)| h == host);
        if self.machines.agents.reads.iter().any(|r| on_host(&r.id)) {
            let here: Vec<String> = (self.machines.agents.reads.iter())
                .filter(|r| on_host(&r.id) && self.machine_transcript_here(&r.id))
                .map(|r| r.id.clone())
                .collect();
            if !here.is_empty() {
                self.answer_machine_reads(|r| here.contains(&r.id), cx);
            }
        }
        let now = Instant::now();
        // The connection itself: one just back from a sleep still sends what it said.
        let connected = (self.machines.get(host)).is_some_and(|m| m.reach == Reach::Connected);
        let due: Vec<(String, Ending)> = (self.machines.agents.ending.iter())
            .filter(|(id, e)| {
                on_host(id)
                    && e.due <= now
                    && (self.machine_transcript_here(id) || !connected || e.due + READ_WAIT <= now)
            })
            .map(|(id, e)| (id.clone(), *e))
            .collect();
        for (id, e) in due {
            self.machines.agents.ending.remove(&id);
            self.lineage_turn_ended(&id, e.interrupted, cx);
            self.machine_still_awaited(&id);
            self.machine_thread_told(&id, cx);
        }
    }

    /// A thread cut off when Trek closed there may be taken up again: its starter, told it was
    /// interrupted, hears when that turn ends too.
    fn machine_still_awaited(&mut self, id: &str) {
        if self.machine_cut(id) == Some(Cut::Closed)
            && self.thread(id).is_some_and(|t| t.notify_starter)
        {
            self.await_thread(id);
            self.set_told(id, Some(super::INTERRUPTED));
        }
    }

    /// Machine thread `id`'s turn was told of: its transcript needn't keep coming while nothing
    /// here waits on it (the user hasn't opened it, it's finished or failed, no call waits).
    fn machine_thread_told(&mut self, id: &str, cx: &mut Context<Self>) {
        let waited = self.thread_waiters.get(id).is_some_and(|w| !w.is_empty())
            || self.machines.agents.reads.iter().any(|r| r.id == id)
            || self.machines.agents.ending.contains_key(id)
            || self.machines.agents.expecting.contains_key(id);
        // Not one that waits on the user: its card here goes once the transcript says so.
        let over = matches!(
            self.thread_state(id),
            ThreadState::Finished | ThreadState::Failed | ThreadState::Interrupted
        );
        if waited || !over {
            return;
        }
        self.unfollow_machine_thread_quietly(id, cx);
    }

    /// Machine `host`'s first snapshot since Trek started here. The threads agents here started
    /// there that are still at work (they ran on while Trek was quit) wake those agents when they
    /// end, as they would have. Of one that ended or stopped meanwhile, its agent hears as of any
    /// (`machine_rows_moved`, after this), once: what it was told is kept.
    pub(crate) fn machine_agents_back(&mut self, host: &str, cx: &mut Context<Self>) {
        if !self.machines.agents.heard_from.insert(host.to_string()) {
            return;
        }
        let Some(m) = self.machines.get(host) else {
            return;
        };
        // Each with how it stands (`None`: archived or deleted there), and whether an agent's
        // message waits in it there.
        let back: Vec<(String, Option<ThreadState>, bool)> = (m.entry.started.iter())
            .filter(|(_, s)| s.notify)
            .map(|(tid, _)| {
                let r = m.row_of(tid);
                // Waiting for its connection, it goes on by itself.
                let state = r.map(|r| match stands(r) {
                    ThreadState::Paused if !at_limit(r) => ThreadState::Working,
                    state => state,
                });
                let held = r.is_some_and(|r| r.queued.iter().any(|q| q.from.is_some()));
                (local_id(host, tid), state, held)
            })
            .collect();
        for (id, state, held) in back {
            let Some(state) = state else {
                self.stop_awaiting(&id);
                continue;
            };
            let working = state == ThreadState::Working;
            if !self.awaited.contains_key(&id) {
                // Its end was told of, or a Trek from before kept nothing: how it stands now
                // isn't news, what comes of it is.
                if !matches!(state, ThreadState::Finished | ThreadState::Failed) {
                    self.await_thread(&id);
                    if !working {
                        self.set_told(&id, Some(state.key()));
                    }
                }
            } else if working {
                if self.told(&id) == Some(super::PAUSED) {
                    self.machines.agents.away.insert(id.clone());
                }
                self.awaited_goes_on(&id, cx);
            } else if !held && self.told(&id) != Some(state.key()) {
                self.machines.agents.away.insert(id.clone());
                self.machines.agents.expecting.insert(id, i64::MIN);
            }
        }
    }

    /// Machine `host` can't be reached any more: calls waiting on its threads are answered with
    /// how they were last heard of (they may be working there still), and turns over there are
    /// told of with what came.
    pub(crate) fn machine_agents_lost(&mut self, host: &str, cx: &mut Context<Self>) {
        let on_host = |id: &str| split_id(id).is_some_and(|(h, _)| h == host);
        let waited: Vec<String> = (self.thread_waiters.keys())
            .filter(|id| on_host(id))
            .cloned()
            .collect();
        for id in waited {
            if let Some(waiters) = self.thread_waiters.remove(&id) {
                let answer = self.thread_json(&id, true);
                for (_, w) in waiters {
                    let _ = w.try_send(Reply::Done(Ok(answer.clone())));
                }
            }
        }
        self.answer_machine_reads(|r| on_host(&r.id), cx);
        let ending: Vec<String> = (self.machines.agents.ending.keys())
            .filter(|id| on_host(id))
            .cloned()
            .collect();
        for id in ending {
            if let Some(e) = self.machines.agents.ending.remove(&id) {
                self.lineage_turn_ended(&id, e.interrupted, cx);
                self.machine_still_awaited(&id);
            }
        }
    }

    /// Machine `host` is being forgotten (unpaired here): calls waiting on its threads are
    /// answered, turns over there are told of, and agents waiting to hear how a thread of theirs
    /// there does are told it can't be followed any more. Then nothing here waits on it.
    pub(crate) fn machine_agents_forgotten(&mut self, host: &str, cx: &mut Context<Self>) {
        let Some(name) = self.machines.get(host).map(|m| m.entry.name.clone()) else {
            return;
        };
        self.machine_agents_lost(host, cx);
        self.machine_agents_cut_off(
            host,
            &format!(
                "{name} was unpaired from Trek. It may still be running there; the user can see it on {name}."
            ),
            cx,
        );
    }

    /// Machine `host` stopped letting this computer in (it unpaired it there, its certificate
    /// changed, it speaks another protocol): agents waiting to hear how a thread of theirs there
    /// does are told it can't be followed now, as when it's forgotten here.
    pub(crate) fn machine_agents_shut_out(
        &mut self,
        host: &str,
        why: &str,
        cx: &mut Context<Self>,
    ) {
        let Some(name) = self.machines.get(host).map(|m| m.entry.name.clone()) else {
            return;
        };
        self.machine_agents_cut_off(
            host,
            &format!(
                "{name} stopped letting this computer in ({why}). It may still be running there; the user can see it on {name}, and once they pair it again it can be followed from here."
            ),
            cx,
        );
    }

    /// Agents waiting to hear how a thread of theirs on machine `host` does hear `said` (it can't
    /// be followed any more), unless news of it is still on its way to them; then nothing here
    /// waits on the machine.
    fn machine_agents_cut_off(&mut self, host: &str, said: &str, cx: &mut Context<Self>) {
        let on_host = |id: &str| split_id(id).is_some_and(|(h, _)| h == host);
        let told = |ws: &Self, id: &str| {
            (ws.wakes.values())
                .chain(ws.parked.values())
                .any(|line| line.iter().any(|r| r.id == id))
        };
        let waiting: Vec<String> = (self.awaited.keys())
            .filter(|id| on_host(id) && self.agent_started_there(id) && !told(self, id))
            .cloned()
            .collect();
        for id in waiting {
            self.wake_starter_with(&id, "lost", Some(Outcome::Done(said.to_string())), cx);
        }
        let waited: Vec<String> = (self.awaited.keys())
            .filter(|id| on_host(id))
            .cloned()
            .collect();
        for id in waited {
            self.stop_awaiting(&id);
        }
        let agents = &mut self.machines.agents;
        agents.expecting.retain(|id, _| !on_host(id));
        agents.ending.retain(|id, _| !on_host(id));
        agents.stopped_here.retain(|id| !on_host(id));
        agents.unsure.retain(|id| !on_host(id));
        agents.away.retain(|id| !on_host(id));
        agents.reads.retain(|r| !on_host(&r.id));
        agents.heard_from.remove(host);
    }

    /// Machine `host`'s snapshot came (it's back): a message whose machine dropped the connection
    /// before it answered, and whose thread's row hasn't moved since, didn't go; nothing waits on
    /// it any more. One whose row moved is told of as any (`machine_rows_moved`).
    pub(crate) fn machine_sends_settled(&mut self, host: &str) {
        let on_host = |id: &str| split_id(id).is_some_and(|(h, _)| h == host);
        let unsure: Vec<String> = (self.machines.agents.unsure.iter())
            .filter(|id| on_host(id))
            .cloned()
            .collect();
        for id in unsure {
            self.machines.agents.unsure.remove(&id);
            let Some(&base) = self.machines.agents.expecting.get(&id) else {
                continue;
            };
            let unmoved = self.machines.row_any(&id).is_none_or(|r| {
                r.updated_at <= base
                    && row_state(r) != ThreadState::Working
                    && !r.queued.iter().any(|q| q.from.is_some())
            });
            if unmoved {
                self.machines.agents.expecting.remove(&id);
            }
        }
    }

    /// Rows of machine `host` that continue a thread an agent here started there (it handed off
    /// there): the agent's to follow as that one was, and heard of when it ends if that one was.
    /// Returns their ids there.
    pub(crate) fn machine_handoffs(&mut self, host: &str) -> Vec<String> {
        let mut found: Vec<String> = vec![];
        let Some(m) = self.machines.get_mut(host) else {
            return found;
        };
        // A handoff of a handoff comes in the same snapshot: until there are no more.
        loop {
            let next: Vec<(String, StartedHere)> = (m.rows.iter())
                .filter(|r| !m.entry.started.contains_key(&r.id) && !found.contains(&r.id))
                .filter_map(|r| {
                    let from = m.entry.started.get(r.continued_from.as_deref()?)?;
                    Some((
                        r.id.clone(),
                        StartedHere {
                            by: from.by.clone(),
                            notify: from.notify,
                            at: from.at,
                        },
                    ))
                })
                .collect();
            if next.is_empty() {
                break;
            }
            for (tid, started) in next {
                m.note_started(&tid, started);
                found.push(tid);
            }
        }
        if found.is_empty() {
            return found;
        }
        let notify: Vec<String> = (found.iter())
            .filter(|tid| m.entry.started.get(*tid).is_some_and(|s| s.notify))
            .map(|tid| local_id(host, tid))
            .collect();
        self.machines.save();
        self.threads_gen += 1;
        for id in &notify {
            self.await_thread(id);
        }
        for tid in &found {
            // Any row of it counts: the first that isn't at work ends its turn.
            (self.machines.agents.expecting).insert(local_id(host, tid), i64::MIN);
        }
        found
    }
}
