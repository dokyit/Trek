//! What a job took: what its agents used, and how long each was at it.

use super::{Spans, Stands, Team};
use crate::workspace::Workspace;
use std::collections::HashMap;
use trek_core::pricing::Spend;
use trek_core::store::{Activity, Store, UsageRow, now_ms};
use trek_i18n::t;

/// What a job took, as its store has it.
#[derive(Debug, Clone, Default)]
pub struct Took {
    pub lead: String,
    pub spend: Spend,
    /// Others worked on it on other computers, whose part isn't in `spend`.
    pub elsewhere: bool,
    /// When each was at work on it, turn by turn (unix ms), but for the turn it's on.
    pub turns: HashMap<String, Vec<(i64, i64)>>,
    /// When each last moved as its turns were read, and when it was on the job: read again once
    /// either has changed.
    pub(crate) moved: HashMap<String, (i64, Spans)>,
    /// How many were at work as it was read.
    pub(crate) at_work: usize,
}

/// When one put away since last moved isn't kept: its turns are read each time.
const AWAY: i64 = i64::MIN;

/// What to read of a job.
pub struct Ask {
    lead: String,
    since: i64,
    worked: Vec<(String, Spans)>,
    elsewhere: bool,
    pub(crate) moved: HashMap<String, (i64, Spans)>,
    at_work: usize,
}

impl Ask {
    /// `None`: nobody works for it, nor did.
    pub fn of(ws: &Workspace, team: &Team) -> Option<Self> {
        let moved = team.worked.iter().map(|(id, spans)| {
            // Its turn's end moves it.
            let at = ws.thread(id).map_or(AWAY, |t| t.updated_at);
            (id.clone(), (at, spans.clone()))
        });
        Some(Self {
            lead: team.lead.clone(),
            since: team.since?,
            worked: team.worked.clone(),
            elsewhere: team.elsewhere,
            moved: moved.collect(),
            at_work: team.count(Stands::live),
        })
    }

    /// Read it, with the turns `was` has of those that haven't moved since. Not on the main
    /// thread.
    pub fn read(self, store: &Store, was: Option<Took>) -> Took {
        let ids: Vec<String> = self.worked.iter().map(|(id, _)| id.clone()).collect();
        let rows = store.usage_of(&ids).unwrap_or_default();
        let spans: HashMap<&str, &Spans> = (self.worked.iter())
            .map(|(id, spans)| (id.as_str(), spans))
            .collect();
        // What the lead used before its first worker started isn't the job's, nor what one used
        // before it came to it or after it left.
        let of_it = |r: &&UsageRow| {
            let on = |(from, to): &(i64, Option<i64>)| r.at >= *from && to.is_none_or(|t| r.at < t);
            r.at >= self.since
                && (spans.get(r.thread_id.as_str())).is_some_and(|spans| spans.iter().any(on))
        };
        let spend = UsageRow::spend(rows.iter().filter(of_it));
        let was = was.filter(|w| w.lead == self.lead).unwrap_or_default();
        let still = |id: &String| {
            let at = self.moved.get(id);
            at.is_some_and(|(at, _)| *at != AWAY) && at == was.moved.get(id)
        };
        let (kept, again): (Vec<String>, Vec<String>) = self.moved.keys().cloned().partition(still);
        let mut turns: HashMap<String, Vec<(i64, i64)>> = (kept.into_iter())
            .filter_map(|id| Some((id.clone(), was.turns.get(&id)?.clone())))
            .collect();
        for (id, a) in store.activity_of(&again).unwrap_or_default() {
            let (Activity::TurnEnd { at, took_secs } | Activity::TurnStopped { at, took_secs, .. }) =
                a
            else {
                continue;
            };
            if at < self.since {
                continue;
            }
            let from = at - i64::from(took_secs) * 1_000;
            // As much of it as it was on the job: none of one that began once it had left.
            let of_it = (spans.get(id.as_str()).into_iter().flat_map(|s| s.iter()))
                .filter(|(on, left)| at >= *on && left.is_none_or(|left| from < left))
                .map(|(on, left)| (from.max(*on), left.map_or(at, |left| at.min(left))));
            turns.entry(id.clone()).or_default().extend(of_it);
        }
        Took {
            lead: self.lead,
            spend,
            elsewhere: self.elsewhere,
            turns,
            moved: self.moved,
            at_work: self.at_work,
        }
    }
}

impl Took {
    /// When the job ended, as far as it's known: nobody is at work, nor was as this was read.
    pub fn ended(&self, team: &Team) -> Option<i64> {
        (self.at_work == 0 && team.count(Stands::live) == 0)
            .then(|| self.turns.values().flatten().map(|(_, to)| *to).max())?
    }

    /// Until when `team`'s job has gone on, going by what it `took`. `None`: it's over, and since
    /// when isn't known here, where others worked on it on other computers.
    pub fn until(took: Option<&Self>, team: &Team) -> Option<i64> {
        if team.elsewhere && team.count(Stands::live) == 0 {
            return None;
        }
        let ended = took.and_then(|t| t.ended(team));
        Some(ended.unwrap_or_else(now_ms))
    }

    /// What it used, in words: of this computer alone where others worked on it elsewhere.
    pub fn cost(&self) -> Option<String> {
        let s = &self.spend;
        let used = match (s.usd() > 0. && s.unpriced() == 0, s.tokens()) {
            (true, _) => t!("cost-at-api-prices", cost = crate::cost::usd(s.usd())),
            (false, 0) => return None,
            (false, n) => t!("team-used", tokens = crate::cost::fmt_tokens(n)),
        };
        Some(match self.elsewhere {
            true => t!("team-used-here", used = used),
            false => used,
        })
    }
}
