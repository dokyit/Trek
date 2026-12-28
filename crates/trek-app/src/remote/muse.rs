//! Muse in a phone's Bots (feature `bots`, the reply's `muse`): how its use of Trek stands, what it
//! may do here and what it did lately, as its settings on the Mac say it (`bots/muse_settings.rs`).
//!
//! A phone can turn Muse off and nothing else. Turning it on, and letting it do more, are the
//! Mac's: there's no request for either. What opens the way to Trek stays here too: the Worker's
//! address, its key, and Muse's are in nothing a phone is sent.

use crate::bots::muse_words;
use crate::workspace::Workspace;
use gpui_kit::Context;
use trek_core::bots::muse_link::State;
use trek_i18n::said;
use trek_remote as tr;

/// The most of its activity a phone is sent.
const NOTES: usize = 20;

/// How Muse stands while it's on.
fn standing(state: Option<&State>) -> (tr::MuseState, String) {
    let state = state.unwrap_or(&State::Connecting);
    let wire = match state {
        State::Connecting => tr::MuseState::Connecting,
        State::Connected => tr::MuseState::Connected,
        // Why says what was on the way to the Worker, so it stays here with its address.
        State::Unreachable(_) => {
            return (tr::MuseState::CantReach, "Can't reach the Worker".into());
        }
        State::Refused | State::Locked | State::NotThere | State::Replaced => {
            tr::MuseState::CantReach
        }
    };
    (wire, muse_words(state).0.into())
}

impl Workspace {
    /// Muse as a phone shows it, if it's been added.
    pub(super) fn remote_muse(&self) -> Option<tr::MuseRow> {
        let bot = self.muse_bot()?;
        let on = bot.control.as_ref().filter(|c| c.on);
        let (state, words) = match on {
            Some(_) => standing(self.bots.muse.state.as_ref()),
            None => (tr::MuseState::Off, "Off".into()),
        };
        let projects = on.map(|c| match c.all_projects {
            true => vec![tr::MuseProject {
                name: "All projects".into(),
            }],
            false => (self.workspace_projects().into_iter())
                .filter(|p| c.allows(&p.path))
                .map(|p| tr::MuseProject {
                    name: p.name.clone(),
                })
                .collect(),
        });
        let activity = self.bots.log(&bot.id).map(|log| {
            (log.recent_activity(NOTES).into_iter())
                .map(|e| tr::MuseNote {
                    at: e.at,
                    text: e.text.into(),
                    failed: e.failed,
                })
                .collect()
        });
        Some(tr::MuseRow {
            id: bot.id.clone(),
            name: bot.name.clone(),
            avatar: Some(super::integrations::avatar_hash(&bot.avatar())),
            state,
            words,
            may: on.map(|c| c.mode.label().to_string()).unwrap_or_default(),
            projects: projects.unwrap_or_default(),
            activity: activity.unwrap_or_default(),
        })
    }

    /// What a phone asked of Muse: to turn it off, or it's refused.
    pub(super) fn remote_muse_action(
        &mut self,
        req: &tr::BotActionRequest,
        cx: &mut Context<Self>,
    ) -> tr::HostResult<()> {
        match req {
            tr::BotActionRequest::TurnOff { .. } => {
                self.muse_off_noted(said!("bot-log-muse-off-phone"), cx);
                Ok(())
            }
            _ => Err(tr::HostError::bad_request(format!(
                "Change what Muse may do in Trek on {}.",
                crate::remote::host_info().name
            ))),
        }
    }
}
