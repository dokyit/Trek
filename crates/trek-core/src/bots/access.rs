//! What one of Trek's own bots may do: an access level of its own, the connections it's given,
//! and permission rules for it alone (docs/bot-staff-plan.md, Phase 1).
//!
//! A bot's threads used to start from the composer's current settings, Full access included,
//! with every MCP server the agent loads (on Claude Code, every claude.ai connector on the
//! account). Now:
//!
//! - its level is its own, `Ask` unless the owner picks another, and never Full access;
//! - it gets only the connections in its list: Trek's own tools by name, and the owner's
//!   connections from Settings › Connections, each through Trek, which reads every call
//!   (`crate::staff::classify`): sending, submitting, deleting, spending and sharing wait on the
//!   owner's card every time, and a tool Trek can't read is blocked;
//! - the agent's own servers (Claude Code's claude.ai connectors and its config, Codex's) are
//!   left out of its sessions altogether;
//! - its rules come before the owner's, for its threads only.
//!
//! A bot made before this has no `access`: it's given the safe set, and what it had then is
//! kept in `before`, so the owner sees what changed and can give any of it back.

use crate::HandHolding;
use crate::permission_rules::PermissionRule;
use serde::{Deserialize, Serialize};

/// The levels a bot can have: Full access isn't one. A bot can be reached from a phone or a chat
/// app, and runs on a timer with nobody watching.
pub const LEVELS: [HandHolding; 3] = [
    HandHolding::Supervised,
    HandHolding::AutoAcceptEdits,
    HandHolding::Auto,
];

/// Trek's own tool servers a bot can be given, with the name the owner sees. Its transcript
/// tools (`trek-orchestrate`, without sub-agents) every bot has.
pub const TREK_TOOLS: [(&str, &str); 6] = [
    ("trek-browser", "Browser"),
    ("trek-computer", "Computer use"),
    ("trek-phone", "iPhone"),
    ("trek-simulator", "Simulator"),
    ("trek-video", "Video"),
    (crate::app_store_connect::SERVER, "App Store Connect"),
];

/// The name the owner sees for connection `name`: Trek's own by its word, the owner's as named.
pub fn shown_name(name: &str) -> String {
    TREK_TOOLS
        .iter()
        .find(|(n, _)| *n == name)
        .map(|(_, shown)| shown.to_string())
        .unwrap_or_else(|| name.to_string())
}

/// Whether `name` is one of Trek's own tool servers (not a connection of the owner's).
pub fn is_trek_tool(name: &str) -> bool {
    TREK_TOOLS.iter().any(|(n, _)| *n == name)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Access {
    /// How much it asks: one of [`LEVELS`].
    #[serde(default = "supervised")]
    pub level: HandHolding,
    /// The connections it may use, by server name: Trek's own ([`TREK_TOOLS`]) and the owner's
    /// (Settings › Connections). Anything else isn't in its sessions.
    #[serde(default)]
    pub connections: Vec<String>,
    /// Permission rules for its threads alone, tried before the owner's.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<PermissionRule>,
    /// What it had before bots had access of their own: shown in its settings until the owner
    /// dismisses it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<Before>,
}

fn supervised() -> HandHolding {
    HandHolding::Supervised
}

impl Default for Access {
    fn default() -> Self {
        Access::safe()
    }
}

/// What a bot made before access existed ran with, when Trek moved it to the safe set.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Before {
    /// The composer's level its threads copied then.
    pub level: HandHolding,
    /// The connections its sessions had then (Trek's tools and the owner's connections).
    #[serde(default)]
    pub connections: Vec<String>,
    /// Whether the agent's own servers (claude.ai connectors and its config) were in its sessions.
    #[serde(default)]
    pub agent_servers: bool,
}

impl Access {
    /// The safe set: asks before edits and commands, no connections, no rules of its own.
    pub fn safe() -> Self {
        Access {
            level: HandHolding::Supervised,
            connections: vec![],
            rules: vec![],
            before: None,
        }
    }

    /// The level its threads run at: its own, held to [`LEVELS`].
    pub fn level(&self) -> HandHolding {
        match self.level {
            HandHolding::FullAccess => HandHolding::Auto,
            l => l,
        }
    }

    /// Whether it may use connection `name` (Trek's tool server or the owner's connection), as
    /// a session or a tool name spells it.
    pub fn has(&self, name: &str) -> bool {
        let spelled = crate::staff::tool_spelling(name);
        self.connections
            .iter()
            .any(|c| c == name || crate::staff::tool_spelling(c) == spelled)
    }

    /// Give or take connection `name`.
    pub fn set(&mut self, name: &str, on: bool) {
        self.connections.retain(|c| c != name);
        if on {
            self.connections.push(name.to_string());
        }
    }

    /// The safe set for a bot made before access existed, with what it had then in `before`.
    pub fn moved(level: HandHolding, connections: Vec<String>, agent_servers: bool) -> Self {
        Access {
            before: Some(Before {
                level,
                connections,
                agent_servers,
            }),
            ..Access::safe()
        }
    }

    /// What changed for a bot moved to the safe set, in a line for its Activity.
    pub fn moved_note(&self) -> Option<String> {
        let before = self.before.as_ref()?;
        let mut lost = vec![];
        if before.level != self.level() {
            lost.push(format!(
                "its level is now {} (its threads had copied {} from the composer)",
                self.level().label(),
                before.level.label()
            ));
        }
        let gone: Vec<String> = before
            .connections
            .iter()
            .filter(|c| !self.has(c))
            .map(|c| shown_name(c))
            .collect();
        if !gone.is_empty() {
            lost.push(format!("it no longer has {}", gone.join(", ")));
        }
        if before.agent_servers {
            lost.push("the agent's own connectors (claude.ai, its MCP config) are left out".into());
        }
        lost.push(
            "sending, submitting, deleting, spending and sharing now ask you every time".into(),
        );
        Some(format!(
            "Access is now the bot's own: {}. Give any of it back in its settings › Access.",
            lost.join("; ")
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bot_never_runs_at_full_access() {
        let a = Access {
            level: HandHolding::FullAccess,
            ..Access::safe()
        };
        assert_eq!(a.level(), HandHolding::Auto);
        assert!(!LEVELS.contains(&HandHolding::FullAccess));
        assert_eq!(Access::default().level(), HandHolding::Supervised);
    }

    #[test]
    fn grants_match_however_the_agent_spells_the_server() {
        let mut a = Access::safe();
        a.set("My Linear", true);
        assert!(a.has("My Linear") && a.has("My_Linear"));
        assert!(!a.has("github"));
        a.set("My Linear", false);
        assert!(!a.has("My Linear"));
    }

    #[test]
    fn a_moved_bot_says_what_it_lost() {
        let a = Access::moved(
            HandHolding::FullAccess,
            vec!["trek-browser".into(), "linear".into()],
            true,
        );
        let note = a.moved_note().unwrap();
        assert!(note.contains("Supervised"), "{note}");
        assert!(note.contains("Full access"), "{note}");
        assert!(note.contains("Browser, linear"), "{note}");
        assert!(note.contains("claude.ai"), "{note}");
        assert!(Access::safe().moved_note().is_none());
    }

    #[test]
    fn it_reads_back_as_written_and_old_records_have_none() {
        let a = Access::moved(HandHolding::Auto, vec!["x".into()], false);
        let text = serde_json::to_string(&a).unwrap();
        assert_eq!(serde_json::from_str::<Access>(&text).unwrap(), a);
        let empty: Access = serde_json::from_str("{}").unwrap();
        assert_eq!(empty.level(), HandHolding::Supervised);
        assert!(empty.connections.is_empty());
    }
}
