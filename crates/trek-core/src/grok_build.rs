//! Grok Build, which Trek knows under two ids. Cursor was renamed to it on 30 November 2026
//! (grok.com/news/cursor-is-now-grok-build): its agent CLI (`cursor-agent acp`, Trek's
//! `acp:cursor`) and xAI's Grok CLI (`grok agent stdio`, Trek's `acp:grok`) are one product now,
//! and the unified CLI (2.x) installs as `grok`, answering to `cursor-agent` too where nothing
//! else does.
//!
//! Threads, settings, accounts and phones hold either id, so both stay and both run. What people
//! see is one Grok Build:
//!
//! - Nothing installed: one row to install, `acp:grok`'s.
//! - Only the old Cursor CLI: its row alone, under the new name. It still works, and still updates.
//! - Only `grok`, or a `cursor-agent` that is that same program: `acp:grok`'s row alone. A thread
//!   on `acp:cursor` runs on it.
//! - Both, as two programs: both rows, the old one saying so in its name (`old_name`).

use crate::agent_update::parse_version;
use crate::detect::{Availability, DetectedAgent};
use crate::types::AgentId;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, Ordering};
use trek_i18n::t;

pub const NAME: &str = "Grok Build";
/// The ids (`AgentId::Acp`): the CLI Trek installs, and the one that was Cursor's.
pub const ID: &str = "grok";
pub const OLD_ID: &str = "cursor";

/// `acp:cursor`'s name in a list that has both, in the user's language.
fn old_name() -> String {
    t!("agent-grok-build-old")
}

/// Which of the two CLIs this computer has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Here {
    Neither,
    Old,
    /// `grok`, whether or not `cursor-agent` is another name for it.
    New,
    /// Two programs.
    Both,
}

/// What detection last found (`note`), for the names and lines that only have an id to go by.
static HERE: AtomicU8 = AtomicU8::new(Here::Neither as u8);

fn noted() -> Here {
    [Here::Old, Here::New, Here::Both]
        .into_iter()
        .find(|h| *h as u8 == HERE.load(Ordering::Relaxed))
        .unwrap_or(Here::Neither)
}

/// Keep what `agents` says, for `name` and `old_login`.
pub fn note(agents: &[DetectedAgent]) {
    HERE.store(here(agents) as u8, Ordering::Relaxed);
}

/// Whether `agent` is one of the two.
pub fn is(agent: &AgentId) -> bool {
    matches!(agent, AgentId::Acp(id) if id == ID || id == OLD_ID)
}

/// The name of the agent `id`, when it's one of the two.
pub fn name(id: &str) -> Option<String> {
    name_as(id, noted())
}

/// What to call `agent` in a list that has both of the two, though they're one program here.
pub fn beside(agent: &AgentId) -> String {
    match agent {
        AgentId::Acp(id) if id == OLD_ID => old_name(),
        other => other.display_name(),
    }
}

fn name_as(id: &str, here: Here) -> Option<String> {
    match id {
        OLD_ID if here == Here::Both => Some(old_name()),
        ID | OLD_ID => Some(NAME.into()),
        _ => None,
    }
}

/// The line that signs in `acp:cursor`: the unified CLI's where that's what runs it.
pub(crate) fn old_login() -> &'static str {
    old_login_as(noted())
}

fn old_login_as(here: Here) -> &'static str {
    if here == Here::New {
        "grok login"
    } else {
        "cursor-agent login"
    }
}

/// `version`, as `cursor-agent --version` says it, is the unified CLI's ("grok 2.0.25 (…)"), not
/// Cursor's own, which are dates ("2026.10.01-e373342").
pub fn is_unified(version: &str) -> bool {
    major(version).is_some_and(|major| major < 2000)
}

fn major(version: &str) -> Option<u32> {
    parse_version(version)?.split('.').next()?.parse().ok()
}

fn found<'a>(agents: &'a [DetectedAgent], id: &str) -> Option<&'a DetectedAgent> {
    agents.iter().find(|a| {
        matches!(&a.agent, AgentId::Acp(i) if i == id)
            && a.availability != Availability::NotInstalled
    })
}

/// Which of the two `agents` has.
pub fn here(agents: &[DetectedAgent]) -> Here {
    match (found(agents, OLD_ID), found(agents, ID)) {
        (None, None) => Here::Neither,
        (Some(_), None) => Here::Old,
        (None, Some(_)) => Here::New,
        (Some(old), Some(new)) if same_program(old, new) => Here::New,
        (Some(_), Some(_)) => Here::Both,
    }
}

fn same_program(old: &DetectedAgent, new: &DetectedAgent) -> bool {
    let real = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    let one_file = matches!((&old.path, &new.path), (Some(a), Some(b)) if real(a) == real(b));
    // Installed twice, it's still one product at one version line. Grok's own 1.x is another.
    one_file
        || old.version.as_deref().is_some_and(is_unified)
            && new.version.as_deref().is_some_and(|v| major(v) >= Some(2))
}

/// The one of the two that lists leave out, given what's here: they'd show the product twice.
/// It still runs the threads already on it.
pub fn hidden(agents: &[DetectedAgent]) -> Option<AgentId> {
    let id = match here(agents) {
        Here::Neither | Here::New => OLD_ID,
        Here::Old => ID,
        Here::Both => return None,
    };
    Some(AgentId::Acp(id.into()))
}

/// `agent`, or the other of the two where lists show that one instead (`hidden`).
pub fn shown(agents: &[DetectedAgent], agent: &AgentId) -> AgentId {
    match agent {
        AgentId::Acp(id) if is(agent) && hidden(agents).as_ref() == Some(agent) => {
            AgentId::Acp(if id == ID { OLD_ID } else { ID }.into())
        }
        other => other.clone(),
    }
}

/// Set right what was looked for one binary at a time: with `grok` here and no `cursor-agent`,
/// `acp:cursor` is there too (`grok` runs it, `command`), and each has its name.
pub fn settle(agents: &mut [DetectedAgent]) {
    let new = found(agents, ID).map(|a| (a.path.clone(), a.version.clone()));
    if let Some((path, version)) = new
        && found(agents, OLD_ID).is_none()
        && let Some(old) = agents
            .iter_mut()
            .find(|a| a.agent == AgentId::Acp(OLD_ID.into()))
    {
        old.path = path;
        old.version = version;
        old.availability = Availability::Ready;
        old.install_hint = None;
    }
    name_again(agents);
}

/// Give the two their names as they are now: what's here, and the user's language, may have
/// changed since `agents` was made.
pub fn name_again(agents: &mut [DetectedAgent]) {
    let here = here(agents);
    for a in agents {
        if let AgentId::Acp(id) = &a.agent
            && let Some(name) = name_as(id, here)
        {
            a.name = name;
        }
    }
}

/// The program and arguments that start `acp:cursor` as an ACP server: `cursor-agent` as ever,
/// or `grok` where only that is, or where they're one file (`which` finds a program). `None`
/// with neither.
pub fn command(which: impl Fn(&str) -> Option<PathBuf>) -> Option<(PathBuf, Vec<String>)> {
    let start = |id: &str| {
        let a = crate::catalog::ACP_AGENTS.iter().find(|a| a.id == id)?;
        let args = a.args.iter().map(|s| s.to_string()).collect();
        Some((which(a.binary)?, args))
    };
    let (old, new) = (start(OLD_ID), start(ID));
    let real = |c: &Option<(PathBuf, _)>| std::fs::canonicalize(&c.as_ref()?.0).ok();
    if real(&old).is_some() && real(&old) == real(&new) {
        return new;
    }
    old.or(new)
}

#[cfg(test)]
mod tests {
    use super::*;

    const OLD_VERSION: &str = "2026.10.01-e373342";
    const NEW_VERSION: &str = "grok 2.0.25 (d45bc0d81417) [stable]";

    fn row(id: &str, at: Option<(&str, &str)>) -> DetectedAgent {
        DetectedAgent {
            agent: AgentId::Acp(id.into()),
            name: "?".into(),
            path: at.map(|(path, _)| path.into()),
            version: at.map(|(_, version)| version.into()),
            availability: if at.is_some() {
                Availability::Ready
            } else {
                Availability::NotInstalled
            },
            models: vec![],
            install_hint: at.is_none().then(|| "install".into()),
        }
    }

    /// What's found, settled: which are here, the rows people see, and all the names.
    fn settled(
        old: Option<(&str, &str)>,
        new: Option<(&str, &str)>,
    ) -> (Vec<DetectedAgent>, Vec<(String, String)>) {
        let mut agents = vec![row(ID, new), row(OLD_ID, old)];
        settle(&mut agents);
        let hidden = hidden(&agents);
        let shown = agents
            .iter()
            .filter(|a| Some(&a.agent) != hidden.as_ref())
            .map(|a| (a.agent.key(), a.name.clone()))
            .collect();
        (agents, shown)
    }

    fn rows(rows: &[(&str, &str)]) -> Vec<(String, String)> {
        rows.iter()
            .map(|(k, n)| (k.to_string(), n.to_string()))
            .collect()
    }

    #[test]
    fn with_neither_there_is_one_row_to_install() {
        let (agents, shown) = settled(None, None);
        assert_eq!(shown, rows(&[("acp:grok", "Grok Build")]));
        assert!(
            agents
                .iter()
                .all(|a| a.availability == Availability::NotInstalled)
        );
    }

    #[test]
    fn the_old_cli_alone_is_found_and_has_the_new_name() {
        let (agents, shown) = settled(Some(("/b/cursor-agent", OLD_VERSION)), None);
        assert_eq!(shown, rows(&[("acp:cursor", "Grok Build")]));
        assert_eq!(
            agents[1].path.as_deref(),
            Some(Path::new("/b/cursor-agent"))
        );
        assert_eq!(agents[0].availability, Availability::NotInstalled);
    }

    #[test]
    fn the_new_cli_alone_is_one_row_and_runs_the_old_id_too() {
        for version in [NEW_VERSION, "grok 1.0.116 (d45bc0d81417) [stable]"] {
            let (agents, shown) = settled(None, Some(("/b/grok", version)));
            assert_eq!(shown, rows(&[("acp:grok", "Grok Build")]));
            assert_eq!(agents[1].availability, Availability::Ready);
            assert_eq!(agents[1].path, agents[0].path);
            assert_eq!(agents[1].install_hint, None);
            // Settling again changes nothing.
            let mut again = agents.clone();
            settle(&mut again);
            assert_eq!(hidden(&again), Some(AgentId::Acp("cursor".into())));
        }
    }

    #[test]
    fn a_cursor_agent_that_is_the_new_cli_is_not_a_second_row() {
        // By what it says it is, wherever its file is.
        let (_, shown) = settled(
            Some(("/b/cursor-agent", NEW_VERSION)),
            Some(("/b/grok", NEW_VERSION)),
        );
        assert_eq!(shown, rows(&[("acp:grok", "Grok Build")]));
        // Beside Grok's own 1.x, though, it's another program, and the newer one.
        let (_, shown) = settled(
            Some(("/b/cursor-agent", NEW_VERSION)),
            Some(("/b/grok", "grok 1.0.116 (d45bc0d81417) [stable]")),
        );
        assert_eq!(shown.len(), 2);
        // By its file, when neither said a version.
        let (_, shown) = settled(Some(("/b/agent-host", "")), Some(("/b/agent-host", "")));
        assert_eq!(shown, rows(&[("acp:grok", "Grok Build")]));
    }

    #[test]
    fn two_programs_are_two_rows_told_apart() {
        for new in [NEW_VERSION, "grok 1.0.116 (d45bc0d81417) [stable]"] {
            let (_, shown) = settled(
                Some(("/b/cursor-agent", OLD_VERSION)),
                Some(("/b/grok", new)),
            );
            assert_eq!(
                shown,
                rows(&[
                    ("acp:grok", "Grok Build"),
                    ("acp:cursor", "Grok Build (old Cursor app)")
                ])
            );
        }
        // One that said no version isn't taken for the other.
        let mut agents = vec![
            row(ID, Some(("/b/grok", NEW_VERSION))),
            row(OLD_ID, Some(("/b/cursor-agent", ""))),
        ];
        agents[1].version = None;
        assert_eq!(here(&agents), Here::Both);
    }

    #[test]
    fn the_old_id_starts_whichever_is_here() {
        let with = |there: &'static [&'static str]| {
            command(move |b| there.contains(&b).then(|| PathBuf::from(b)))
                .map(|(p, args)| format!("{} {}", p.display(), args.join(" ")))
        };
        let old = Some("cursor-agent acp".to_string());
        assert_eq!(with(&["cursor-agent"]), old);
        assert_eq!(with(&["cursor-agent", "grok"]), old);
        assert_eq!(with(&["grok"]), Some("grok agent stdio".into()));
        assert_eq!(with(&[]), None);
    }

    /// The unified installer links `cursor-agent` to `grok`'s own file: started as `grok` is.
    /// On Unix only: the installer makes no such link on Windows.
    #[cfg(unix)]
    #[test]
    fn one_file_under_both_names_starts_as_grok_does() {
        let dir = std::env::temp_dir().join(format!("trek-grok-build-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("agent-host"), "").unwrap();
        for name in ["grok", "cursor-agent"] {
            let _ = std::fs::remove_file(dir.join(name));
            std::os::unix::fs::symlink(dir.join("agent-host"), dir.join(name)).unwrap();
        }
        let (program, args) = command(|b| Some(dir.join(b))).unwrap();
        assert_eq!(program, dir.join("grok"));
        assert_eq!(args, ["agent", "stdio"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_hidden_one_stands_for_the_shown() {
        let (new, old) = (AgentId::Acp(ID.into()), AgentId::Acp(OLD_ID.into()));
        let (only_new, _) = settled(None, Some(("/b/grok", NEW_VERSION)));
        assert_eq!(shown(&only_new, &old), new);
        assert_eq!(shown(&only_new, &new), new);
        let (only_old, _) = settled(Some(("/b/cursor-agent", OLD_VERSION)), None);
        assert_eq!(shown(&only_old, &new), old);
        let (both, _) = settled(
            Some(("/b/cursor-agent", OLD_VERSION)),
            Some(("/b/grok", NEW_VERSION)),
        );
        assert_eq!(shown(&both, &old), old);
        assert_eq!(shown(&both, &AgentId::Codex), AgentId::Codex);
    }

    #[test]
    fn stored_ids_still_mean_what_they_did() {
        for id in [ID, OLD_ID] {
            let key = format!("acp:{id}");
            let agent = AgentId::from_key(&key);
            assert_eq!(agent, AgentId::Acp(id.into()));
            assert_eq!(agent.key(), key);
            assert!(is(&agent));
            assert_eq!(agent.display_name(), "Grok Build");
            assert!(crate::catalog::agent_setup(id).is_some());
        }
        assert!(!is(&AgentId::Codex));
        assert_eq!(name("devin"), None);
        assert_eq!(old_login_as(Here::Old), "cursor-agent login");
        assert_eq!(old_login_as(Here::New), "grok login");
        assert_eq!(old_login_as(Here::Both), "cursor-agent login");
    }

    #[test]
    fn a_version_tells_the_two_apart() {
        assert!(is_unified(NEW_VERSION));
        assert!(!is_unified(OLD_VERSION));
        assert!(!is_unified(""));
    }
}
