//! What one of Trek's own bots may do: an access level of its own, the connections it's given,
//! and permission rules for it alone.
//!
//! A bot's threads used to start from the composer's current settings, Full access included,
//! with every MCP server the agent loads (on Claude Code, every claude.ai connector on the
//! account). Now:
//!
//! - its level is its own, `Ask` unless the owner picks another, and never Full access;
//! - it gets only what it's given ([`Grant`]): Trek's own tools by name, and the owner's
//!   connections from Settings › Connections, one account at a time or every account of a kind
//!   (several Gmail accounts, say), each through Trek, which reads every call
//!   (`crate::staff::classify`): sending, submitting, deleting, spending and sharing wait on the
//!   owner's card every time, and a tool Trek can't read is blocked;
//! - the agent's own servers (Claude Code's claude.ai connectors and its config, Codex's) are
//!   left out of its sessions altogether;
//! - its rules come before the owner's, for its threads only.
//!
//! A bot made before this has no `access`: it's given the safe set, and what it had then is
//! kept in `before`, so the owner sees what changed and can give any of it back.

use crate::permission_rules::PermissionRule;
use crate::{Effort, HandHolding};
use serde::{Deserialize, Serialize};
use trek_i18n::{Said, said};

/// The levels a bot can have: Full access isn't one. A bot can be reached from a phone or a chat
/// app, and runs on a timer with nobody watching.
pub const LEVELS: [HandHolding; 3] = [
    HandHolding::Supervised,
    HandHolding::AutoAcceptEdits,
    HandHolding::Auto,
];

/// The iPhone tool. Unlike the others it asks nothing of its own: a bot that has it has the phone.
pub const PHONE: &str = "trek-phone";

/// What giving a bot [`PHONE`] means, under its switch.
pub fn phone_means() -> Said {
    said!("bot-phone-means")
}

/// The same in passing, in a list of what a bot uses.
pub const PHONE_MEANS_SHORT: &str = "your whole iPhone without asking, its texts too";

/// Trek's own tool servers a bot can be given, with the message of the name the owner sees. Its
/// transcript tools (`trek-orchestrate`, without sub-agents) every bot has.
const TREK_TOOLS: [(&str, &str); 14] = [
    ("trek-browser", "settings-browser"),
    ("trek-computer", "settings-computer-use"),
    (PHONE, "bot-tool-iphone"),
    ("trek-simulator", "palette-simulator"),
    ("trek-video", "settings-video"),
    (crate::app_store_connect::SERVER, "bot-tool-app-store"),
    // The owner's day (docs/ground-worker.md), each on its own.
    (crate::ground::CONTACTS, "bot-tool-contacts"),
    (crate::ground::CALENDAR, "bot-tool-calendar"),
    (crate::ground::REMINDERS, "bot-tool-reminders"),
    (crate::ground::MESSAGES, "bot-tool-texts"),
    (crate::ground::SCHOOL, "bot-tool-feeds"),
    // The Career template's (docs/career.md), each on its own.
    (crate::desk::CV, "bot-tool-cv"),
    (crate::desk::PROFILE, "bot-tool-profile"),
    (crate::desk::JOBS, "bot-tool-jobs"),
];

/// The name the owner sees for connection `name`: Trek's own by its word, the owner's as named.
pub fn shown_name(name: &str) -> Said {
    TREK_TOOLS
        .iter()
        .find(|(n, _)| *n == name)
        .map_or_else(|| name.into(), |(_, key)| Said::message(key, []))
}

/// The tool servers of [`TREK_TOOLS`], by name.
pub fn trek_tools() -> impl Iterator<Item = &'static str> {
    TREK_TOOLS.iter().map(|(n, _)| *n)
}

/// Whether `name` is one of Trek's own tool servers (not a connection of the owner's).
pub fn is_trek_tool(name: &str) -> bool {
    TREK_TOOLS.iter().any(|(n, _)| *n == name)
}

/// One thing a bot is given. Written as a plain name for one connection, so a list from before
/// kinds and accounts reads as it was.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Grant {
    /// One connection, by its server name: one of Trek's tools ([`TREK_TOOLS`]) or one of the
    /// owner's connections. The owner's accounts are a connection each (every Gmail account
    /// added is its own sign-in, `gmail`, `gmail-2`…), so this is one account.
    Connection(String),
    /// Every connection of one kind, a listed integration's id (`gmail`, `outlook`;
    /// `crate::mcp_catalog::Entry::id`), the ones the owner adds later included.
    Kind { kind: String },
    /// Some accounts inside one connection that holds several. It gives nothing until that connection holds a
    /// bot to them ([`Access::accounts_in`]): never the whole connection.
    Accounts {
        connection: String,
        accounts: Vec<String>,
    },
}

/// A connection as a grant is checked against: its server name, and its kind when it's a
/// listed integration (`crate::mcp_catalog::of`).
#[derive(Debug, Clone, Copy)]
pub struct Conn<'a> {
    pub name: &'a str,
    pub kind: Option<&'a str>,
}

impl<'a> Conn<'a> {
    /// A connection with no kind: one of Trek's tools, or one the owner added by hand.
    pub fn named(name: &'a str) -> Self {
        Conn { name, kind: None }
    }
}

/// Whether names `a` and `b` are one server's, however an agent spells it.
fn same_server(a: &str, b: &str) -> bool {
    a == b || crate::staff::tool_spelling(a) == crate::staff::tool_spelling(b)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Access {
    /// How much it asks: one of [`LEVELS`].
    #[serde(default = "supervised")]
    pub level: HandHolding,
    /// What it may use: Trek's own tools ([`TREK_TOOLS`]) and the owner's connections (Settings ›
    /// Connections), by account or by kind. Anything else isn't in its sessions.
    #[serde(default)]
    pub connections: Vec<Grant>,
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

    /// Whether it may use connection `c` whole: given by name (as a session or a tool name
    /// spells it) or by its kind.
    pub fn has(&self, c: Conn) -> bool {
        self.connections.iter().any(|g| match g {
            Grant::Connection(name) => same_server(name, c.name),
            Grant::Kind { kind } => c.kind.is_some_and(|k| k.eq_ignore_ascii_case(kind)),
            Grant::Accounts { .. } => false,
        })
    }

    /// The accounts it may use inside connection `name`, a connection that holds several:
    /// none given, `None`; the whole connection, every account; else those named.
    pub fn accounts_in(&self, c: Conn) -> Option<Vec<String>> {
        if self.has(c) {
            return Some(vec![]);
        }
        let named: Vec<String> = self
            .connections
            .iter()
            .filter_map(|g| match g {
                Grant::Accounts {
                    connection,
                    accounts,
                } if same_server(connection, c.name) => Some(accounts.clone()),
                _ => None,
            })
            .flatten()
            .collect();
        (!named.is_empty()).then_some(named)
    }

    /// Whether it's given every connection of kind `kind`.
    pub fn has_kind(&self, kind: &str) -> bool {
        self.connections
            .iter()
            .any(|g| matches!(g, Grant::Kind { kind: k } if k.eq_ignore_ascii_case(kind)))
    }

    /// Give or take connection `name` (one account, or one of Trek's tools).
    pub fn set(&mut self, name: &str, on: bool) {
        self.connections
            .retain(|g| !matches!(g, Grant::Connection(n) if n == name));
        if on {
            self.connections.push(Grant::Connection(name.to_string()));
        }
    }

    /// Give or take every connection of kind `kind`, the ones added later included.
    pub fn set_kind(&mut self, kind: &str, on: bool) {
        self.connections
            .retain(|g| !matches!(g, Grant::Kind { kind: k } if k == kind));
        if on {
            self.connections.push(Grant::Kind {
                kind: kind.to_string(),
            });
        }
    }

    /// Take away every grant of connection `name` (one account, or accounts inside it): it was
    /// removed or renamed, and the next account added may be given its name. Whether any went.
    pub fn forget_connection(&mut self, name: &str) -> bool {
        let before = self.connections.len();
        self.connections.retain(|g| match g {
            Grant::Connection(n) => !same_server(n, name),
            Grant::Accounts { connection, .. } => !same_server(connection, name),
            Grant::Kind { .. } => true,
        });
        before != self.connections.len()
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
    pub fn moved_note(&self) -> Option<Said> {
        let before = self.before.as_ref()?;
        let mut lost = vec![];
        if before.level != self.level() {
            lost.push(said!(
                "bot-access-lost-level",
                level = level_name(self.level()),
                before = level_name(before.level)
            ));
        }
        let gone = before
            .connections
            .iter()
            .filter(|c| !self.has(Conn::named(c)))
            .map(|c| shown_name(c))
            .reduce(|all, one| all.and(", ", one));
        if let Some(gone) = gone {
            lost.push(said!("bot-access-lost-connections", connections = gone));
        }
        if before.agent_servers {
            lost.push(said!("bot-access-lost-connectors"));
        }
        let asks = said!("bot-access-now-asks");
        let lost = lost
            .into_iter()
            .chain([asks])
            .reduce(|all, one| all.and("; ", one));
        Some(said!("bot-access-moved", lost = lost?))
    }
}

/// `effort` as the owner sees it.
pub fn effort_name(effort: Effort) -> Said {
    match effort {
        Effort::Off => said!("effort-off"),
        Effort::Minimal => said!("effort-minimal"),
        Effort::Low => said!("effort-low"),
        Effort::Medium => said!("effort-medium"),
        Effort::High => said!("effort-high"),
        Effort::XHigh => said!("effort-xhigh"),
        Effort::Max => said!("effort-max"),
    }
}

/// `level` as the owner sees it.
pub fn level_name(level: HandHolding) -> Said {
    match level {
        HandHolding::Supervised => said!("palette-supervised"),
        HandHolding::AutoAcceptEdits => said!("palette-edits"),
        HandHolding::Auto => said!("palette-auto"),
        HandHolding::FullAccess => said!("palette-full"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_bot_has_no_iphone_and_its_switch_says_what_it_means() {
        let new = Access::safe();
        assert!(!new.has(Conn::named(PHONE)) && new.connections.is_empty());
        for said in ["whole iPhone", "without asking", "send texts"] {
            assert!(phone_means().contains(said), "{said}");
        }
    }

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
        assert!(a.has(Conn::named("My Linear")) && a.has(Conn::named("My_Linear")));
        assert!(!a.has(Conn::named("github")));
        a.set("My Linear", false);
        assert!(!a.has(Conn::named("My Linear")));
    }

    #[test]
    fn a_removed_connections_grants_go_with_it() {
        let mut a = Access::safe();
        a.set("gmail", true);
        a.set("gmail-2", true);
        a.set_kind("gmail", true);
        a.connections.push(Grant::Accounts {
            connection: "gmail-2".into(),
            accounts: vec!["Work".into()],
        });
        assert!(a.forget_connection("gmail-2"));
        let later = Conn {
            name: "gmail-2",
            kind: None,
        };
        assert!(!a.has(later), "the next account named gmail-2 isn't given");
        assert_eq!(a.accounts_in(later), None);
        // The rest stay: the other account, and every account of the kind.
        assert!(a.has(Conn::named("gmail")) && a.has_kind("gmail"));
        assert!(!a.forget_connection("gmail-2"), "nothing left to take");
    }

    #[test]
    fn several_accounts_of_a_kind_are_given_one_by_one_or_all_at_once() {
        let work = Conn {
            name: "gmail",
            kind: Some("gmail"),
        };
        let home = Conn {
            name: "gmail-2",
            kind: Some("gmail"),
        };
        let mut a = Access::safe();
        a.set("gmail", true);
        assert!(a.has(work) && !a.has(home));
        // Every account of the kind: the one added later too, and no other kind.
        a.set_kind("gmail", true);
        assert!(a.has(work) && a.has(home) && a.has_kind("gmail"));
        let later = Conn {
            name: "gmail-3",
            kind: Some("gmail"),
        };
        assert!(a.has(later));
        let outlook = Conn {
            name: "outlook",
            kind: Some("outlook"),
        };
        assert!(!a.has(outlook));
        a.set_kind("gmail", false);
        assert!(a.has(work) && !a.has(home));
    }

    #[test]
    fn accounts_inside_a_connection_never_give_all_of_it() {
        let apple = Conn::named("trek-apple");
        let mut a = Access::safe();
        assert_eq!(a.accounts_in(apple), None);
        a.connections.push(Grant::Accounts {
            connection: "trek-apple".into(),
            accounts: vec!["iCloud".into()],
        });
        assert!(!a.has(apple));
        assert_eq!(a.accounts_in(apple), Some(vec!["iCloud".to_string()]));
        a.set("trek-apple", true);
        assert_eq!(a.accounts_in(apple), Some(vec![]));
    }

    #[test]
    fn a_list_from_before_kinds_reads_as_it_was() {
        let old: Access =
            serde_json::from_str(r#"{"level":"auto","connections":["trek-browser","mail"]}"#)
                .unwrap();
        assert_eq!(
            old.connections,
            [
                Grant::Connection("trek-browser".into()),
                Grant::Connection("mail".into())
            ]
        );
        let mut a = old.clone();
        a.set_kind("gmail", true);
        a.connections.push(Grant::Accounts {
            connection: "trek-apple".into(),
            accounts: vec!["iCloud".into()],
        });
        let text = serde_json::to_string(&a).unwrap();
        assert!(
            text.contains(r#""mail""#) && text.contains(r#"{"kind":"gmail"}"#),
            "{text}"
        );
        assert_eq!(serde_json::from_str::<Access>(&text).unwrap(), a);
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
