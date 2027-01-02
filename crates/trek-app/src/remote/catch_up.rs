//! What the phones caught up with in Trek 0.4.84 (`trek_remote::protocol::catch_up`): the agent's
//! word on what a command is for, fast mode, the sign-in offered where a turn failed for want of
//! one, each account's usage, and Basecamp's "Waited on you". All of it is what this computer's
//! own screens show.

use super::agent_ref;
use crate::basecamp::{thread_waited, waited};
use crate::workspace::accounts::not_signed_in;
use crate::workspace::permission_requests::about_line_in_english;
use crate::workspace::usage::UsageRow;
use crate::workspace::{PendingPermission, Scope, Workspace};
use trek_core::AgentId;
use trek_core::basecamp::insights::{Picked, Waits};
use trek_core::store::{Item, Thread};
use trek_remote as tr;

/// The line under a card's command, as the card here has it, in English as all a phone is told.
pub(super) fn about(ws: &Workspace, id: &str, p: &PendingPermission) -> Option<String> {
    about_line_in_english(&ws.thread(id)?.agent.display_name(), p)
}

/// A row's limits, each with when it was read where that's before the others.
pub(super) fn usage_limits(row: &UsageRow) -> Vec<tr::UsageLimit> {
    row.limits
        .iter()
        .map(|l| tr::UsageLimit {
            label: l.label.clone(),
            percent: l.percent,
            resets_at: l.resets_at,
            window: l.window.clone(),
            as_of: row.older_than_the_rest(&l.label),
        })
        .collect()
}

impl Workspace {
    /// Fast mode is on for `t`, as its model pill shows it: not for a model that has none.
    pub(super) fn remote_fast(&self, t: &Thread) -> bool {
        self.live.get(&t.id).is_some_and(|l| l.fast) && {
            let on = self.chosen_prefs_in(&Scope::Thread(t.id.clone()));
            self.has_fast(&on.agent, on.model.as_deref()).is_ok()
        }
    }

    /// Refused for a model with no fast mode, which the composer here doesn't offer it for either.
    pub(super) fn has_fast(&self, agent: &AgentId, model: Option<&str>) -> tr::HostResult<()> {
        match crate::composer::fast_tier(&self.models_with(agent, model), model) {
            Some(_) => Ok(()),
            None => Err(tr::HostError::bad_request(format!(
                "{} has no fast mode",
                model.map_or_else(|| agent.display_name(), str::to_string)
            ))),
        }
    }

    /// The Sign in button under `t`'s last word, when it has one here.
    pub(super) fn remote_turn_sign_in(&self, t: &Thread) -> Option<tr::TurnSignIn> {
        let Item::Error { text } = self.live.get(&t.id)?.items.last()? else {
            return None;
        };
        let name = t.agent.display_name();
        self.sign_in_offered(&t.id, &t.agent, text)
            .then(|| tr::TurnSignIn {
                agent: t.agent.key(),
                label: format!("Sign in to {name}"),
                hint: crate::workspace::sign_in_hint(&name).as_str().to_string(),
            })
    }

    /// `agent`'s other accounts, as the Usage card lists them under its own row.
    pub(super) fn remote_accounts(&self, agent: &AgentId) -> Vec<tr::AccountUsage> {
        let row = |u: UsageRow| {
            Some(tr::AccountUsage {
                label: self.usage_row_label(&u)?,
                limits: usage_limits(&u),
                plan: u.plan,
                note: u.note.map(String::from),
                // An agent's own words may quote its config folder, which is named by the
                // account's id: they stay here.
                error: u
                    .error
                    .map(|e| match u.old.is_some() || e == not_signed_in() {
                        true => e.into(),
                        false => "Couldn't read its usage".to_string(),
                    }),
                no_limits: u.no_limits,
                as_of: u.as_of,
            })
        };
        self.account_rows(agent)
            .into_iter()
            .filter_map(row)
            .collect()
    }

    /// "Waited on you" and the list behind it: `found` is that list, longest in all first.
    pub(super) fn waits_for_phone(
        &self,
        waits: &Waits,
        found: &[Picked],
        by_id: impl Fn(&str) -> Option<tr::ProjectRef>,
        by_name: impl Fn(&str) -> Option<tr::ProjectRef>,
    ) -> Option<tr::BasecampWaits> {
        (waits.count > 0).then(|| tr::BasecampWaits {
            asks: waits.count as u32,
            median: waited(waits.median_ms),
            average: waited(waits.average_ms()),
            longest: waited(waits.longest_ms),
            threads: found
                .iter()
                .take(tr::MAX_WAITED_THREADS)
                .map(|p| tr::WaitedThread {
                    thread_id: p.id.clone(),
                    title: p.title.clone(),
                    agent: agent_ref(&p.agent),
                    project: (self.thread(&p.id))
                        .and_then(|t| by_id(t.project_id.as_deref()?))
                        .or_else(|| by_name(p.project.as_deref()?)),
                    sub_agent: p.sub_agent,
                    waited: thread_waited(p.waited_ms),
                    longest: thread_waited(p.longest_wait_ms),
                })
                .collect(),
            more: found.len().saturating_sub(tr::MAX_WAITED_THREADS) as u32,
        })
    }
}
