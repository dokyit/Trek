//! A bot set up from a phone (feature `bot_setup`): the kinds New bot offers here with what each
//! needs, what one is given as it's made, and a change to one of Trek's own. The same checks and
//! words as Bots here.
//!
//! What a bot may do isn't a phone's to change: its level, connections and rules are read there,
//! and a new one is given at most what its kind offers.

use super::bot_chats::TEXT;
use super::integrations::bad;
use crate::bots::first_up;
use crate::workspace::Workspace;
use crate::workspace::bot_access::{role_access, upkeep_in};
use gpui_kit::Context;
use std::path::PathBuf;
use trek_core::AgentId;
use trek_core::bots::access::Access;
use trek_core::bots::{
    Avatar, Bot, PALS, Role, Schedule, TrekBot, Uses, When, events, memory, partner, roles_when,
};
use trek_i18n::said;
use trek_remote as tr;

/// The longest name, role or note a phone may give, in characters.
const SHORT: usize = 400;

/// What a bot made from a phone is given.
#[derive(Default)]
pub(super) struct Given {
    pub project: Option<PathBuf>,
    /// None: the safe set.
    pub access: Option<Access>,
}

impl Workspace {
    pub(super) fn remote_bot_kinds(&mut self, cx: &mut Context<Self>) -> tr::BotKinds {
        self.bots_ensure(cx);
        // Whether Career can offer a GitHub profile: known by the time it's asked again.
        self.github_check(cx);
        let kinds = (When::ALL.into_iter().flat_map(roles_when))
            .map(|r| self.phone_kind(r))
            .collect();
        tr::BotKinds { kinds }
    }

    fn phone_kind(&self, r: &'static Role) -> tr::BotKind {
        let access = role_access(r);
        let level = self.bot_level(&access);
        // As New bot fills them in; written as `edit` and a phone's own picker write a schedule,
        // since a role's may be put another way.
        let (schedule, routine) = match r.key == partner::KEY {
            true => (partner::NUDGE.text(), partner::ROUTINE),
            false => (
                Schedule::parse(r.schedule).map_or(String::new(), Schedule::text),
                r.routine,
            ),
        };
        let gives: Vec<tr::BotGive> = (self.role_gives(r).into_iter())
            .map(|g| tr::BotGive {
                on: access.has(self.conn(&g.name)),
                key: g.name,
                title: g.title.into(),
                note: g.note.into(),
            })
            .collect();
        let free = match Avatar::available(&self.bots.bots, r.pal) {
            Avatar::Pal(n) if n != r.pal => Some(n),
            _ => None,
        };
        tr::BotKind {
            free,
            role: tr::BotRole {
                key: r.key.into(),
                title: r.title().into(),
                blurb: r.blurb().into(),
                name: r.name.into(),
                pal: r.pal,
                instructions: r.instructions.into(),
            },
            when: r.when().label().map(String::from),
            runs: first_up(&r.runs()),
            schedule,
            routine: routine.into(),
            needs: match r.uses {
                Uses::Nothing => None,
                Uses::Mail => Some(tr::BotNeeds::Mail),
                Uses::Career => Some(tr::BotNeeds::Career),
                Uses::Project => Some(tr::BotNeeds::Project),
            },
            missing: (r.uses == Uses::Mail && gives.is_empty())
                .then(|| said!("bot-mail-none").into()),
            gives,
            may: Some(tr::BotMay {
                level: level.label().into(),
                words: level.description().into(),
                ..Default::default()
            }),
            ends: (r.uses == Uses::Project).then(|| said!("bot-upkeep-ends").into()),
        }
    }

    /// What `req` gives a new bot in role `r`, checked against what that role offers.
    pub(super) fn phone_gives(
        &self,
        r: &'static Role,
        req: &tr::BotHireRequest,
    ) -> tr::HostResult<Given> {
        let mut out = Given::default();
        if r.uses == Uses::Nothing {
            return Ok(out);
        }
        // Only what was picked: a phone that says nothing gives nothing.
        let offered = self.role_gives(r);
        let mut access = role_access(r);
        for g in &offered {
            access.set(&g.name, req.gives.contains(&g.name));
        }
        if req
            .gives
            .iter()
            .any(|k| offered.iter().all(|g| g.name != *k))
        {
            return Err(bad("That isn't there to give any more. Look again."));
        }
        match r.uses {
            Uses::Project => {
                let id = (req.project_id.as_deref().filter(|p| !p.is_empty()))
                    .ok_or_else(|| bad("Choose the project it works in."))?;
                let project = (self.project(id))
                    .ok_or_else(|| tr::HostError::not_found("No such project"))?;
                out.project = Some(upkeep_in(&project.path).map_err(bad)?);
            }
            Uses::Mail => {
                if req.gives.len() > 1 {
                    return Err(bad("Pick one inbox."));
                }
                let named = [&req.people, &req.about]
                    .into_iter()
                    .any(|typed| !events::names(typed).is_empty());
                if named && let Some(why) = self.mail_unready(&access) {
                    return Err(bad(why));
                }
            }
            Uses::Career | Uses::Nothing => {}
        }
        out.access = Some(access);
        Ok(out)
    }

    /// What a form to change `b` starts with.
    pub(super) fn bot_editable(&self, b: &Bot, t: &TrekBot) -> tr::BotEditable {
        tr::BotEditable {
            name: b.name.clone(),
            role: t.role.clone(),
            agent: t.agent.clone(),
            pal: match b.avatar() {
                Avatar::Pal(n) => Some(n),
                Avatar::Image(_) => None,
            },
            schedule: t.schedule.map(Schedule::text).unwrap_or_default(),
            cut: [("instructions", &t.instructions), ("routine", &t.routine)]
                .into_iter()
                .filter(|(_, text)| text.len() > TEXT)
                .map(|(what, _)| what.to_string())
                .collect(),
            fixed: self.schedule_fixed(&b.id).map(String::from),
        }
    }

    pub(super) fn remote_bot_edit(
        &mut self,
        req: tr::BotEditRequest,
        cx: &mut Context<Self>,
    ) -> tr::HostResult<tr::BotPage> {
        let b = self.phone_bot(&req.bot_id, cx)?;
        self.bots_are_here().map_err(bad)?;
        let words = crate::words::words();
        let Some(was) = b.trek.clone() else {
            return Err(bad(format!(
                "Only Trek's own bots can be changed from a phone. Change {} on {}.",
                b.name, words.this_computer
            )));
        };
        // Everything is looked at before anything is changed.
        let short = |what: &str, text: &Option<String>| match text {
            Some(t) if t.chars().count() > SHORT => Err(bad(format!("That {what} is too long."))),
            Some(t) => Ok(Some(t.trim().to_string())),
            None => Ok(None),
        };
        let long = |what: &str, text: &Option<String>, was: &str| match text {
            Some(_) if was.len() > TEXT => Err(bad(format!(
                "Its {what} are too long to change from a phone. Change them on {}.",
                words.this_computer
            ))),
            Some(t) if t.trim().len() > TEXT => Err(bad(format!("Those {what} are too long."))),
            Some(t) => Ok(Some(t.trim().to_string())),
            None => Ok(None),
        };
        let name = short("name", &req.name)?;
        if name.as_deref() == Some("") {
            return Err(bad("Give the bot a name."));
        }
        let mut now = was.clone();
        if let Some(role) = short("role", &req.role)? {
            now.role = role;
        }
        if let Some(text) = long("instructions", &req.instructions, &was.instructions)? {
            now.instructions = text;
        }
        if let Some(text) = long("words for each run", &req.routine, &was.routine)? {
            now.routine = text;
        }
        if let Some(text) = &req.schedule {
            now.schedule = match text.trim() {
                "" => None,
                said => Some(Schedule::parse(said).map_err(bad)?),
            };
        }
        if let Some(key) = &req.agent {
            let agent = Some(key.trim()).filter(|k| !k.is_empty());
            // The one it's on stays, with its model, ready or not.
            if agent != was.agent.as_deref() {
                if let Some(k) = agent
                    && !self.bot_agents().contains(&AgentId::from_key(k))
                {
                    return Err(bad(format!(
                        "A bot can't run on that agent on {}.",
                        words.this_computer
                    )));
                }
                now.agent = agent.map(str::to_string);
                (now.model, now.effort) = (None, None);
            }
        }
        let look = match req.pal {
            Some(n) if !(1..=2 * PALS).contains(&n) => {
                return Err(bad(format!(
                    "{} doesn't have that character.",
                    words.this_computer
                )));
            }
            Some(n) => Some(Avatar::pal(n)).filter(|a| *a != b.avatar()),
            None => None,
        };
        if look.is_some()
            && let Some(why) = self.schedule_fixed(&b.id)
        {
            return Err(bad(why));
        }
        if let Some(edit) = &req.memory {
            self.phone_note(&b.id, edit)?;
        }
        if name.as_ref().is_some_and(|n| *n != b.name) || now != was {
            self.bot_configure_own(&b.id, name, Some(now), cx)
                .map_err(bad)?;
        }
        if let Some(look) = look {
            self.bot_set_avatar(&b.id, look, cx).map_err(bad)?;
        }
        match req.memory {
            Some(tr::BotMemoryEdit::Add { text }) => {
                self.bot_memory_add(&b.id, &text, cx);
            }
            Some(tr::BotMemoryEdit::Change { note_id, text }) => {
                self.bot_memory_edit(&b.id, &note_id, &text, cx)
            }
            Some(tr::BotMemoryEdit::Pin { note_id, pinned }) => {
                self.bot_memory_pin(&b.id, &note_id, pinned, cx)
            }
            Some(tr::BotMemoryEdit::Forget { note_id }) => {
                self.bot_memory_forget(&b.id, &note_id, cx)
            }
            None => {}
        }
        self.remote_bot_page(&b.id, cx)
    }

    /// Whether `edit` can be made to bot `id`'s memory.
    fn phone_note(&self, id: &str, edit: &tr::BotMemoryEdit) -> tr::HostResult<()> {
        use tr::BotMemoryEdit as E;
        let (note, text) = match edit {
            E::Add { text } => (None, Some(text)),
            E::Change { note_id, text } => (Some(note_id), Some(text)),
            E::Pin { note_id, .. } | E::Forget { note_id } => (Some(note_id), None),
        };
        if text.is_some_and(|t| memory::is_nothing(t)) {
            return Err(bad("Write what it should remember."));
        }
        if text.is_some_and(|t| t.chars().count() > SHORT) {
            return Err(bad("That note is too long."));
        }
        let gone = |n: &String| self.bot_memory(id).notes.iter().all(|x| x.id != *n);
        if note.is_some_and(gone) {
            return Err(tr::HostError::not_found(
                "It doesn't remember that any more.",
            ));
        }
        Ok(())
    }
}
