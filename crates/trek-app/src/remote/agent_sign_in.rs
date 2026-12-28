//! An agent's sign-in started from a phone (feature `agent_sign_in`): what Settings › Agents ›
//! Sign in does here, for a subscription only its maker's own app may use. The page or terminal
//! opens on this computer and the person finishes it here; the phone hears that it started, then
//! sees the agent in the snapshot once it's signed in. No code, address or token goes to a phone.

use crate::workspace::{Workspace, WorkspaceEvent};
use gpui_kit::Context;
use trek_core::detect::{Availability, DetectedAgent};
use trek_core::{AgentId, catalog, registry};
use trek_remote as tr;

/// Where an agent is put in, turned on and signed in on the computer.
const WHERE: &str = "Settings › Agents & Subscriptions";
/// How long a window opened for a terminal has to come up before the terminal is asked for.
const WINDOW_UP: std::time::Duration = std::time::Duration::from_millis(500);

/// The found agent a phone means by `key`: that one, or its maker's other one where only that is
/// here (Google Antigravity from the registry, for Antigravity CLI).
fn meant<'a>(agents: &'a [DetectedAgent], key: &str) -> Result<&'a DetectedAgent, String> {
    let agent = trek_core::grok_build::shown(agents, &AgentId::from_key(key));
    let here = |a: &&DetectedAgent| a.availability != Availability::NotInstalled;
    let by_id = agents.iter().find(|a| a.agent == agent);
    let other = || {
        agents.iter().filter(here).find(|a| match &a.agent {
            AgentId::Acp(id) => registry::same_maker_cli(id).as_ref() == Some(&agent),
            _ => false,
        })
    };
    by_id.filter(here).or_else(other).ok_or_else(|| {
        // Its name only when it's one Trek knows: a phone's words aren't repeated.
        let name = by_id.map_or("That agent", |a| a.name.as_str());
        format!("{name} isn't installed on this computer. Add it in Trek there, in {WHERE}.")
    })
}

impl Workspace {
    /// `agent_sign_in`: answered once the sign-in is open here, or with why it isn't.
    pub(super) fn remote_agent_sign_in(
        &mut self,
        key: &str,
        reply: tr::Reply<()>,
        cx: &mut Context<Self>,
    ) {
        let command = match self.start_agent_sign_in(key, cx) {
            Ok(Some(command)) => command,
            Ok(None) => return drop(reply.send(Ok(()))),
            Err(e) => return drop(reply.send(Err(e))),
        };
        if self.main_window.is_some() {
            cx.emit(command);
            return drop(reply.send(Ok(())));
        }
        // Its terminal is the main window's, which is closed: that opens first.
        cx.emit(WorkspaceEvent::ActivateMain);
        let key = key.to_string();
        cx.spawn(async move |this, cx| {
            // A window opened just now hears nothing until it's up.
            cx.background_executor().timer(WINDOW_UP).await;
            let _ = this.update(cx, |this, cx| {
                let _ = reply.send(if this.main_window.is_some() {
                    cx.emit(command);
                    Ok(())
                } else {
                    this.login_over(Some(&key));
                    Err(tr::HostError::conflict(
                        "Trek's window is closed on that computer. Open it there, then try again.",
                    ))
                });
            });
        })
        .detach();
    }

    /// Starts the sign-in of the agent a phone means by `key`: what's left to run in the
    /// terminal, if it's one of those that need it.
    fn start_agent_sign_in(
        &mut self,
        key: &str,
        cx: &mut Context<Self>,
    ) -> tr::HostResult<Option<WorkspaceEvent>> {
        let found = meant(&self.agents, key).map_err(tr::HostError::bad_request)?;
        let (agent, name) = (found.agent.clone(), found.name.clone());
        let key = agent.key();
        if self.settings.disabled_agents.contains(&key) {
            return Err(tr::HostError::conflict(format!(
                "{name} is turned off on this computer. Turn it on in Trek there, in {WHERE}."
            )));
        }
        // Signed in since the phone looked: nothing to start. Unless a turn has just failed for want
        // of it: an agent found with a login it can't use any more looks ready.
        let offered = || {
            (self.threads.iter()).any(|t| t.agent == agent && self.remote_turn_sign_in(t).is_some())
        };
        if self.ready_agents_found().contains(&agent) && !offered() {
            return Ok(None);
        }
        // A page in the browser, which may have been closed: asked for again, it opens afresh.
        if matches!(agent, AgentId::Acp(_)) {
            self.authenticate_acp_agent(&key, None, cx);
            return Ok(None);
        }
        let Some(setup) = catalog::agent_setup(&key) else {
            return Err(tr::HostError::bad_request(format!(
                "{name} has no sign-in to start."
            )));
        };
        // Its terminal is open already, from here or from Settings.
        if self.login_open(&key, Some(setup.login)) {
            return Err(tr::HostError::conflict(format!(
                "{name}'s sign-in is already open on this computer. Finish it there."
            )));
        }
        self.login_opened(&key, cx);
        Ok(Some(WorkspaceEvent::RunInTerminal {
            command: setup.login.to_string(),
            cwd: None,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(key: &str, name: &str, availability: Availability) -> DetectedAgent {
        DetectedAgent {
            agent: AgentId::from_key(key),
            name: name.into(),
            path: None,
            version: None,
            availability,
            models: Vec::new(),
            install_hint: None,
        }
    }

    #[test]
    fn a_phone_signs_in_an_agent_thats_here() {
        let agents = [
            found("claude-code", "Claude Code", Availability::NeedsLogin),
            found("acp:grok", "Grok Build", Availability::NotInstalled),
            found("acp:cursor", "Grok Build", Availability::NotInstalled),
            found(
                "acp:antigravity",
                "Antigravity CLI",
                Availability::NotInstalled,
            ),
            found(
                "acp:antigravity-acp",
                "Google Antigravity",
                Availability::Ready,
            ),
        ];
        assert_eq!(meant(&agents, "claude-code").unwrap().name, "Claude Code");
        assert_eq!(
            meant(&agents, "acp:antigravity").unwrap().name,
            "Google Antigravity",
            "the one of the two that's here"
        );
        let why = meant(&agents, "acp:cursor").unwrap_err();
        assert!(
            why.starts_with("Grok Build isn't installed on this computer."),
            "{why}"
        );
        // Grok Build is asked for by its own id, and the old CLI of it answers where only that is.
        let old = [
            found("acp:grok", "Grok Build", Availability::NotInstalled),
            found("acp:cursor", "Grok Build", Availability::Ready),
        ];
        let mut new = [
            found("acp:grok", "Grok Build", Availability::Ready),
            found("acp:cursor", "Grok Build", Availability::NotInstalled),
        ];
        new[0].path = Some("/usr/local/bin/grok".into());
        trek_core::grok_build::settle(&mut new);
        for key in ["acp:grok", "acp:cursor"] {
            assert_eq!(meant(&old, key).unwrap().agent.key(), "acp:cursor");
            assert_eq!(meant(&new, key).unwrap().agent.key(), "acp:grok");
        }
        let why = meant(&agents, "acp:rm -rf ~").unwrap_err();
        assert!(why.starts_with("That agent isn't installed"), "{why}");
    }
}
