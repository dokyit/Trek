//! Grok Build's two ids (`trek_core::grok_build`) in the workspace. Where they're one program,
//! what's asked, switched or updated by one of them goes for both.

use super::{Workspace, grok_agent};
use trek_agents::AcpInfo;
use trek_core::{AgentId, grok_build};
use trek_i18n::Said;

/// Grok Build under the id it had as Cursor.
pub(super) const OLD: &str = "acp:cursor";

impl Workspace {
    /// Both ids are here, and one program.
    pub(super) fn one_grok_build(&self) -> bool {
        grok_build::here(&self.agents) == grok_build::Here::New
    }

    /// Of Grok Build's two ids, the one that would show it twice (`grok_build::hidden`).
    pub fn second_grok_build(&self, agent: &AgentId) -> bool {
        grok_build::is(agent) && grok_build::hidden(&self.agents).as_ref() == Some(agent)
    }

    /// `agent`, or the one lists show in its place.
    pub fn shown_agent(&self, agent: &AgentId) -> AgentId {
        grok_build::shown(&self.agents, agent)
    }

    /// `shown_agent`, by key.
    pub(super) fn shown_key(&self, key: &str) -> String {
        self.shown_agent(&AgentId::from_key(key)).key()
    }

    /// The agents keyed `a` and `b` are started from one CLI.
    pub(super) fn same_cli(&self, a: &str, b: &str) -> bool {
        let ours = |k: &str| k == OLD || k == grok_agent().key();
        a == b || ours(a) && ours(b) && self.one_grok_build()
    }

    /// Keep what the ACP agent keyed `key` said of itself.
    pub(super) fn keep_acp_info(&mut self, key: String, info: Result<AcpInfo, Said>) {
        let new = grok_agent().key();
        let other = if key == new { OLD.to_string() } else { new };
        if self.same_cli(&key, &other) {
            self.acp_info.insert(other, info.clone());
        }
        self.acp_info.insert(key, info);
    }

    /// The models starred in the model menu (`<agent key>/<model>`), each under the agent that's
    /// shown.
    pub fn favorite_models(&self) -> Vec<String> {
        (self.settings.general.favorite_models.iter())
            .map(|f| self.shown_favorite(f))
            .collect()
    }

    fn shown_favorite(&self, favorite: &str) -> String {
        match favorite.split_once('/') {
            Some((agent, model)) => format!("{}/{model}", self.shown_key(agent)),
            None => favorite.to_string(),
        }
    }

    /// Star the model `key`, or take its star away.
    pub fn star_model(&mut self, key: String) {
        let mut kept = self.settings.general.favorite_models.clone();
        kept.retain(|f| self.shown_favorite(f) != key);
        if kept.len() == self.settings.general.favorite_models.len() {
            kept.push(key);
        }
        self.settings.general.favorite_models = kept;
    }

    /// Turn the agent keyed `key` on or off (Settings › Agents).
    pub fn turn_agent(&mut self, key: &str, on: bool) {
        let mut keys = vec![key.to_string()];
        for other in [OLD.to_string(), grok_agent().key()] {
            if other != key && self.same_cli(key, &other) {
                keys.push(other);
            }
        }
        let off = &mut self.settings.disabled_agents;
        off.retain(|d| !keys.contains(d));
        if !on {
            off.extend(keys);
        }
    }

    /// Two programs with a switch each may have become one, with one switch (agents were looked
    /// for): off if the one people see was, unless the other is in use and was on.
    pub(super) fn one_switch(&mut self) {
        let new = grok_agent().key();
        let off = |k: &str| self.settings.disabled_agents.iter().any(|d| d == k);
        if self.one_grok_build() && off(&new) != off(OLD) {
            let on = off(OLD) || self.on_old_grok_build();
            self.turn_agent(&new, on);
        }
    }

    /// Name the agents and their updates again: which of the two are here, or the user's language,
    /// has changed.
    pub fn name_agents_again(&mut self) {
        grok_build::name_again(&mut self.agents);
        trek_core::agent_update::name_again(&mut self.agent_updates.found);
    }

    /// A thread, a project or the default agent is on `acp:cursor`.
    pub(crate) fn on_old_grok_build(&self) -> bool {
        self.settings.general.default_agent == OLD
            || self.threads.iter().any(|t| t.agent.key() == OLD)
            || (self.settings.projects.values()).any(|p| p.agent.as_deref() == Some(OLD))
    }
}

#[cfg(any(feature = "shots", feature = "test-support"))]
impl Workspace {
    /// What detection makes of Grok Build's two CLIs, with made-up ones that are never run: `none`,
    /// `old` (Cursor's `cursor-agent`), `new` (`grok`), `same` (a `cursor-agent` that is `grok`)
    /// or `both`, two programs. For screenshots (`grok-build-demo`) and tests.
    pub fn pretend_grok_build(
        &mut self,
        case: &str,
        cx: &mut gpui_kit::Context<Self>,
    ) -> anyhow::Result<()> {
        use trek_core::detect::{Availability, DetectedAgent};
        const CURSORS: &str = "2026.10.01-e373342";
        const UNIFIED: &str = "grok 2.0.25 (d45bc0d81417) [stable]";
        let (old, new) = match case.trim() {
            "none" => (None, None),
            "old" => (Some(CURSORS), None),
            "new" => (None, Some(UNIFIED)),
            "same" => (Some(UNIFIED), Some(UNIFIED)),
            "both" => (Some(CURSORS), Some(UNIFIED)),
            other => anyhow::bail!("none, old, new, same or both, not {other:?}"),
        };
        self.agents.retain(|a| !grok_build::is(&a.agent));
        for (id, binary, version) in [
            (grok_build::ID, "grok", new),
            (grok_build::OLD_ID, "cursor-agent", old),
        ] {
            let install = trek_core::catalog::agent_setup(id).map(|s| s.install.to_string());
            self.agents.push(DetectedAgent {
                agent: AgentId::Acp(id.into()),
                name: String::new(),
                path: version.map(|_| format!("/made-up/{binary}").into()),
                version: version.map(String::from),
                availability: version.map_or(Availability::NotInstalled, |_| Availability::Ready),
                models: vec![],
                install_hint: install.filter(|_| version.is_none()),
            });
        }
        grok_build::settle(&mut self.agents);
        grok_build::note(&self.agents);
        self.one_switch();
        let models = ["Grok 4.7", "Composer 2"].map(|name| trek_core::catalog::ModelInfo {
            id: name.to_lowercase().replace(' ', "-"),
            name: name.into(),
            efforts: vec![],
            tier: 1,
            fast: None,
            context: None,
            caps: None,
            about: None,
            older: false,
        });
        for id in [grok_build::ID, grok_build::OLD_ID] {
            let agent = AgentId::Acp(id.into());
            self.acp_info.remove(&agent.key());
            if (self.agents.iter())
                .any(|a| a.agent == agent && a.availability == Availability::Ready)
            {
                let info = AcpInfo {
                    models: models.to_vec(),
                    ..Default::default()
                };
                self.acp_info.insert(agent.key(), Ok(info));
            }
        }
        cx.notify();
        Ok(())
    }
}
