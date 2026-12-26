//! Threads of this computer that an agent on another computer paired with it starts and messages
//! (`agent_thread`, `agent_send`; feature `agent_threads`, `docs/MULTI-MACHINE.md`). The other
//! computer holds its agent to the same caps as an agent of its own (`lineage`, `on_machines`):
//! here such a thread is the user's own, as one an agent of this computer starts is, with the
//! agent's messages marked as its (`Queued::sent_by`, named "<its thread> on <its computer>").
//!
//! What the thread asks (an approval, a question, a plan) is the user's to answer, here or from
//! the other computer's screen: unlike what the user types from a phone (`send_typed_to`), an
//! agent's message never answers it, and isn't taken while one is up.
//!
//! None of it happens unless the user here turned on "Agents may start threads here" (Settings ›
//! Phone & Machines) and this computer's agents have Trek's thread tools (Settings › Tools).
//! What comes with a start is kept with the thread (`MachineStart`): how deep it sits in that
//! agent's chain of started threads, and the other computer's rules that ask or refuse, which
//! hold for it and for whatever it starts, hands off to or asks of sub-agents.

use super::super::follow_ups::When;
use super::{ThreadState, WORKTREE_GONE};
use crate::workspace::{Prefs, Workspace};
use gpui_kit::Context;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use trek_core::google::{self, Driver};
use trek_core::lineage::{self, Link};
use trek_core::permission_rules::{PermissionRule, RuleAction, RuleKind};
use trek_core::queue::{Queued, Sender};
use trek_core::{AgentId, HandHolding, ThreadSource};
use trek_remote as tr;

/// What a message from another computer's agent names as the thread that sent it: none of this
/// computer's threads goes by such an id.
pub(crate) const SENT_FROM: &str = "machine-agent:";

/// What came with a thread another computer's agent started here (`Store::machine_starts`).
/// Kept after the thread is deleted: what it started or handed off to holds to the same rules.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct MachineStart {
    /// How many levels down that agent's chain of started threads it sits, counted there (1:
    /// started by a thread the person started). The chain goes on here under the same cap.
    pub depth: usize,
    /// The other computer's rules that ask or refuse, besides this computer's own.
    #[serde(default)]
    pub rules: Vec<PermissionRule>,
}

impl MachineStart {
    /// What comes with a thread the person carried here from another computer: that computer's
    /// `rules`, and no agent's chain. `None` if a rule can't be read.
    pub(in crate::workspace) fn brought(rules: &[tr::AgentRule]) -> Option<Self> {
        Some(Self {
            depth: 0,
            rules: rules_of(rules)?,
        })
    }
}

/// `rules` as they came: those that ask or refuse (one that allows is left out: another
/// computer's rules add care here, never leave). `None` if one can't be read.
pub(in crate::workspace) fn rules_of(rules: &[tr::AgentRule]) -> Option<Vec<PermissionRule>> {
    let word = |s: &str| serde_json::Value::String(s.to_string());
    let mut out = vec![];
    for r in rules {
        let kind: RuleKind = serde_json::from_value(word(&r.kind)).ok()?;
        let action: RuleAction = serde_json::from_value(word(&r.action)).ok()?;
        let rule = PermissionRule::new(kind, r.pattern.clone(), action);
        if action != RuleAction::Allow && !out.contains(&rule) {
            out.push(rule);
        }
    }
    Some(out)
}

/// Whether `thread`, as a lineage row or a message names it, is an agent's on another computer.
pub(crate) fn sent_from_another_computer(thread: &str) -> bool {
    thread.starts_with(SENT_FROM)
}

/// What came with a thread from another computer, as the store keeps it. What can't be read
/// (written by a later Trek, say) keeps the rules that can, and the thread starts no more
/// threads.
fn read_start(data: &str) -> MachineStart {
    if let Ok(start) = serde_json::from_str(data) {
        return start;
    }
    tracing::warn!("what came with a thread another computer started can't all be read");
    let rules = serde_json::from_str::<serde_json::Value>(data)
        .ok()
        .and_then(|v| v.get("rules")?.as_array().cloned())
        .unwrap_or_default()
        .into_iter()
        .filter_map(|r| serde_json::from_value(r).ok())
        .collect();
    MachineStart {
        depth: trek_core::lineage::MAX_DEPTH,
        rules,
    }
}

/// The agent of `from` as the sender of a message.
fn sender(from: &tr::AgentFrom) -> Sender {
    Sender {
        thread: format!("{SENT_FROM}{}", from.thread),
        name: from.label(),
    }
}

impl Workspace {
    /// Whether agents on other computers may start and message threads here: refused, saying
    /// where to turn it on, unless the user did.
    fn machine_agents_let_in(&self) -> tr::HostResult<()> {
        let here = crate::machines::this_name();
        if !self.settings.mobile.agent_threads {
            return Err(tr::HostError::conflict(format!(
                "{here} doesn't let agents on other computers start threads on it. The user can turn on “Agents may start threads here” in Trek's Settings › Phone & Machines on {here}."
            )));
        }
        if !self.settings.tools.orchestration {
            return Err(tr::HostError::conflict(format!(
                "Sub-agent tools are off on {here}, so no agent starts threads on it. The user can turn them on in Trek's Settings › Tools on {here}."
            )));
        }
        Ok(())
    }

    /// What's kept of the threads other computers' agents started here, as the store has it.
    pub(crate) fn load_machine_starts(&mut self) {
        let rows = self.store.machine_starts().unwrap_or_else(|e| {
            tracing::warn!("read threads other computers started: {e:#}");
            vec![]
        });
        self.machines.agents.from_machines = rows
            .into_iter()
            .map(|(id, data)| (id, read_start(&data)))
            .collect();
    }

    /// What came with thread `id` from another computer's agent, if it did: as Trek has it, or
    /// as the store does (a thread merged into another since keeps what came with the one it
    /// replaced, `Store::merge_thread_in`).
    pub(crate) fn machine_start_of(&self, id: &str) -> Option<MachineStart> {
        let starts = &self.machines.agents.from_machines;
        if starts.is_empty() {
            return None;
        }
        starts.get(id).cloned().or_else(|| {
            let data = self.store.machine_start(id).ok().flatten()?;
            Some(read_start(&data))
        })
    }

    /// Keep `start` for thread `id`. Says whether it's saved.
    pub(in crate::workspace) fn keep_machine_start(
        &mut self,
        id: &str,
        start: MachineStart,
    ) -> bool {
        let saved = serde_json::to_string(&start)
            .map_err(anyhow::Error::from)
            .and_then(|data| self.store.set_machine_start(id, Some(&data)));
        if let Err(e) = &saved {
            tracing::warn!("keep what came with a thread another computer started: {e:#}");
        }
        (self.machines.agents.from_machines).insert(id.to_string(), start);
        saved.is_ok()
    }

    /// The rules other computers' agents brought for thread `id`: its own start's, or those of
    /// whatever it came from (the thread that started it, it continues or is a sub-agent or side
    /// chat of), all the way up.
    pub fn rules_from_machines(&self, id: &str) -> Vec<PermissionRule> {
        let mut out: Vec<PermissionRule> = vec![];
        if self.machines.agents.from_machines.is_empty() {
            return out;
        }
        let mut seen: HashSet<String> = HashSet::new();
        let mut next = vec![id.to_string()];
        while let Some(at) = next.pop() {
            if seen.len() > 256 || !seen.insert(at.clone()) {
                continue;
            }
            for r in self
                .machine_start_of(&at)
                .map(|s| s.rules)
                .unwrap_or_default()
            {
                if !out.contains(&r) {
                    out.push(r);
                }
            }
            let t = self
                .thread(&at)
                .cloned()
                .or_else(|| self.store.thread(&at).ok().flatten());
            if let Some(t) = t {
                next.extend(
                    [t.parent_id, t.side_of, t.continued_from, t.started_by]
                        .into_iter()
                        .flatten(),
                );
            }
        }
        out
    }

    /// Start a thread for another computer's agent (`agent_thread`), as `start_thread` starts one
    /// for an agent here: its prompt the first message, sent as the agent's. `access` is what
    /// the other computer asked for, already checked against this one's lock on Full access.
    /// Returns its id.
    pub fn agent_thread_from_machine(
        &mut self,
        req: tr::AgentThreadRequest,
        access: Option<HandHolding>,
        cx: &mut Context<Self>,
    ) -> tr::HostResult<String> {
        self.machine_agents_let_in()?;
        let tr::AgentThreadRequest {
            thread: req,
            title,
            from,
            rules,
        } = req;
        let here = crate::words::words().this_computer;
        let Some(rules) = rules_of(&rules) else {
            return Err(tr::HostError::bad_request(format!(
                "A permission rule that came with it can't be read on {here}, so nothing was started: update Trek on both computers."
            )));
        };
        let prompt = req.text.trim();
        if prompt.is_empty() {
            return Err(tr::HostError::bad_request(
                "start_thread needs a prompt: the thread's whole task.",
            ));
        }
        // Its chain of started threads goes on here, under the cap it has there.
        let depth = usize::try_from(from.depth).unwrap_or(usize::MAX);
        if depth > trek_core::lineage::MAX_DEPTH {
            return Err(tr::HostError::bad_request(format!(
                "That thread is {depth} levels down a chain of threads that agents started, and Trek allows no deeper."
            )));
        }
        let agent = AgentId::from_key(&req.agent);
        if !self.ready_agents().contains(&agent) {
            return Err(tr::HostError::not_found(format!(
                "{} isn't set up on {here}",
                agent.display_name()
            )));
        }
        let project = match req.project_id.as_str() {
            "" => None,
            id => Some(
                self.project(id)
                    .map(|p| p.path.clone())
                    .ok_or_else(|| tr::HostError::not_found("No such project"))?,
            ),
        };
        if req.worktree && !crate::workspace::in_repo(project.as_deref()) {
            return Err(tr::HostError::bad_request(format!(
                "That project isn't a git repository on {here}, so there's no worktree to make: start it without worktree."
            )));
        }
        // A Google thread on a personal plan can't be driven by another agent (`trek_core::google`).
        google::check(&agent, project.as_deref(), Driver::StartThread)
            .map_err(tr::HostError::bad_request)?;
        let models = self.models_for(&agent);
        let model = match &req.model {
            Some(m)
                if !models.is_empty()
                    && !models.iter().any(|i| crate::composer::same_model(m, &i.id)) =>
            {
                return Err(tr::HostError::not_found(format!(
                    "{m} isn't one of {}'s models on {here}",
                    agent.display_name()
                )));
            }
            Some(m) => Some(m.clone()),
            None => match self.default_model_for(&agent) {
                Some(m) => Some(m.id),
                // As for an agent here: the user is asked, and nothing is started.
                None if agent == AgentId::OpenCode && !models.is_empty() => {
                    return Err(tr::HostError::conflict(
                        trek_core::orchestrate::ASK_WHICH_MODEL,
                    ));
                }
                None => None,
            },
        };
        let mut effort = match req.effort.as_deref() {
            Some(e) => trek_core::Effort::parse(e)
                .ok_or_else(|| tr::HostError::bad_request(format!("No effort called {e}")))?,
            None => self.draft_prefs.effort,
        };
        // An effort the model doesn't take becomes the nearest it does.
        if let Some(m) = model
            .as_ref()
            .and_then(|id| {
                models
                    .iter()
                    .find(|m| crate::composer::same_model(id, &m.id))
            })
            .filter(|m| !m.efforts.is_empty())
        {
            effort = effort.clamp_to(&m.efforts);
        }
        if let Some(why) = self.at_limit(&agent, None, model.as_deref()) {
            return Err(tr::HostError::conflict(why));
        }
        let worktree = req.worktree && project.is_some();
        let prefs = Prefs {
            agent,
            model,
            effort,
            // Asking first unless the other computer said otherwise (it asks for no more than its
            // agent has).
            hand_holding: access.unwrap_or(HandHolding::Supervised),
            plan: req.plan,
            fast: false,
            worktree,
            // On the agent's normal login here.
            account: None,
        };
        let named = title
            .map(|t| t.trim().chars().take(80).collect::<String>())
            .filter(|t| !t.is_empty());
        let shown = named.clone();
        let id = self
            .make_thread(
                project,
                prefs,
                shown.as_deref().unwrap_or(prompt),
                false,
                move |t| {
                    // What the agent there knows came with its prompt: not for Muse to look at.
                    t.kept_from_muse = true;
                    if let Some(title) = named {
                        t.title = title;
                    }
                },
                cx,
            )
            .map_err(|e| tr::HostError::other(e.to_string()))?;
        let start = MachineStart { depth, rules };
        self.keep_machine_start(&id, start);
        // Who sent its first message, as a thread an agent here starts says (`link_rows`).
        let by = sender(&from);
        if let Some(live) = self.live.get_mut(&id) {
            live.items
                .push(lineage::row(Link::StartedBy, &by.thread, &by.name));
            live.revision += 1;
        }
        self.persist_items(&id, cx);
        let first = Queued::sent_by(by, prompt);
        self.deliver(&id, first, None, false, cx);
        self.threads_gen += 1;
        cx.notify();
        Ok(id)
    }

    /// A message from another computer's agent to a thread here (`agent_send`), sent as `when`
    /// says, as `send_to_thread` sends one of an agent here. Refused while the thread waits on
    /// the user: the message would answer what only they may.
    pub fn agent_send_from_machine(
        &mut self,
        req: tr::AgentSendRequest,
        cx: &mut Context<Self>,
    ) -> tr::HostResult<tr::AgentSent> {
        self.machine_agents_let_in()?;
        let tr::AgentSendRequest {
            thread_id,
            text,
            from,
            when,
        } = req;
        let Some(t) = self.thread(&thread_id).cloned() else {
            return Err(tr::HostError::not_found("No such thread"));
        };
        // Only a thread of this computer's own sidebar: not one it follows on yet another
        // machine, a sub-agent, a side chat or one another app made.
        if crate::machines::is_remote(&t.id)
            || t.parent_id.is_some()
            || t.side_of.is_some()
            || t.source != ThreadSource::Trek
            || t.imported_title.is_some()
            || t.archived_at.is_some()
        {
            return Err(tr::HostError::bad_request(
                "That thread can't take messages from an agent.",
            ));
        }
        let text = text.trim();
        if text.is_empty() {
            return Err(tr::HostError::bad_request(
                "send_to_thread needs a prompt: the message.",
            ));
        }
        if crate::workspace::worktree_missing(&t) {
            return Err(tr::HostError::conflict(format!(
                "{WORKTREE_GONE} Start a new thread if there's more to do."
            )));
        }
        if let Some(why) = self.carry_closed_why(&t.id) {
            return Err(tr::HostError::conflict(why));
        }
        if self.asks_for_secret(&t.id) || self.thread_state(&t.id) == ThreadState::NeedsApproval {
            return Err(tr::HostError::conflict(
                "It's waiting on the user (an approval or a question): only they can answer that. Try again once they have.",
            ));
        }
        google::check(&t.agent, t.cwd.as_deref(), Driver::SendToThread)
            .map_err(tr::HostError::bad_request)?;
        let when = match when {
            tr::AgentWhen::Now => When::Now,
            tr::AgentWhen::AfterTurn => When::AfterTurn,
            tr::AgentWhen::StopFirst => When::StopFirst,
        };
        let delivery = self.send_from_agent(&t.id, Queued::sent_by(sender(&from), text), when, cx);
        self.threads_gen += 1;
        cx.notify();
        Ok(tr::AgentSent {
            thread_id,
            delivery: delivery.key().to_string(),
            note: delivery.note().to_string(),
        })
    }
}
