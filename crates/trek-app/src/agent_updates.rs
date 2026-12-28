//! Agent CLI updates in the app: what the last check found (`trek_core::agent_update`), the
//! updates asked for and how each went, and the queue that holds an update back while one of
//! that agent's threads is mid-turn (replacing a CLI under a running session can break it).
//! `Workspace` runs the checks and updates (`workspace/agent_updates.rs`) and reports back here.
//!
//! Shown as a quiet card from the sidebar's footer (a pill with the count, only while there's
//! something to install) and on Settings > Agents: one row per agent with installed → latest and
//! an Update button, MonoCode's harness updates in Trek's design.

use crate::fluent;
use crate::scale::{radius, text};
use crate::workspace::{Hold, Workspace};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::collections::HashMap;
use trek_core::AgentId;
use trek_core::agent_update::{AgentVersion, CHECK_EVERY_MS, Outcome};
use trek_i18n::{Said, t};

/// Where an update asked for stands.
#[derive(Debug, Clone, PartialEq)]
pub enum Job {
    /// Waiting its turn: behind another update, or for the agent's running turns to end.
    Queued,
    Running,
    /// `from`: the version it was at.
    Updated {
        from: Option<String>,
        to: String,
        output: String,
    },
    Failed {
        summary: Said,
        output: String,
    },
}

/// What runs an update.
#[derive(Clone, Default)]
pub enum Runner {
    /// The agent's real update command.
    #[default]
    Real,
    /// Pretends (`TREK_AGENT_UPDATES=dry-run`): waits a moment and changes nothing.
    DryRun,
    /// The made-up agents' (`TREK_AGENT_UPDATES=mock`): pretends too, and Pi's fails, so a
    /// failure and its output can be looked at.
    Mock,
    /// Tests decide the outcome.
    #[cfg(any(test, feature = "test-support"))]
    Fake(std::sync::Arc<dyn Fn(&AgentVersion) -> Outcome + Send + Sync>),
    /// Tests: runs until let go, then reaches the newest version.
    #[cfg(any(test, feature = "test-support"))]
    Gated(async_channel::Receiver<()>),
    /// Tests: notes the rows of each run (one, or a batch run as an administrator) and reaches
    /// the newest version.
    #[cfg(any(test, feature = "test-support"))]
    Recorded(std::sync::Arc<std::sync::Mutex<Vec<Vec<String>>>>),
}

impl Runner {
    /// Run the updates of `vs`, started together: a batch of updates run as an administrator
    /// goes in one script, so Windows asks once (`run_elevated`); anything else is one update.
    /// The outcomes are in `vs`' order.
    pub async fn run_all(&self, vs: Vec<AgentVersion>) -> Vec<Outcome> {
        let elevated = vs
            .iter()
            .all(|v| v.command.as_ref().is_some_and(|c| c.elevated));
        match self {
            Runner::Real if vs.len() > 1 && elevated => {
                trek_core::agent_update::run_elevated(&vs).await
            }
            #[cfg(any(test, feature = "test-support"))]
            Runner::Recorded(runs) => {
                runs.lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .push(vs.iter().map(|v| v.id.clone()).collect());
                vs.iter()
                    .map(|v| Outcome::Updated {
                        version: v.latest.clone().unwrap_or_default(),
                        output: String::new(),
                    })
                    .collect()
            }
            _ => {
                let mut outcomes = Vec::with_capacity(vs.len());
                for v in vs {
                    outcomes.push(self.run(v).await);
                }
                outcomes
            }
        }
    }

    pub async fn run(&self, v: AgentVersion) -> Outcome {
        match self {
            Runner::Real => trek_core::agent_update::run_update(&v).await,
            Runner::DryRun => trek_core::agent_update::dry_run(&v).await,
            Runner::Mock if v.id == "pi" => {
                tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
                let output = "npm error code EACCES\nnpm error syscall rename\nnpm error path /usr/local/lib/node_modules/@earendil-works/pi-coding-agent\nnpm error errno -13\nnpm error Your cache folder contains root-owned files.".to_string();
                Outcome::Failed { summary: "npm install -g @earendil-works/pi-coding-agent@latest stopped with code 243.".into(), output }
            }
            Runner::Mock => trek_core::agent_update::dry_run(&v).await,
            #[cfg(any(test, feature = "test-support"))]
            Runner::Fake(f) => f(&v),
            #[cfg(any(test, feature = "test-support"))]
            Runner::Gated(gate) => {
                let _ = gate.recv().await;
                Outcome::Updated {
                    version: v.latest.clone().unwrap_or_default(),
                    output: String::new(),
                }
            }
            #[cfg(any(test, feature = "test-support"))]
            Runner::Recorded(_) => {
                Box::pin(self.run_all(vec![v]))
                    .await
                    .pop()
                    .unwrap_or(Outcome::Failed {
                        summary: Said::default(),
                        output: String::new(),
                    })
            }
        }
    }
}

#[derive(Default)]
pub struct AgentUpdates {
    /// Every agent CLI on this Mac, as the last check found it.
    pub found: Vec<AgentVersion>,
    /// When that check finished (unix ms); 0 = never.
    pub checked_at: i64,
    pub checking: bool,
    /// Updates asked for, by row (`AgentVersion::id`), and the order they were asked in.
    jobs: HashMap<String, Job>,
    order: Vec<String>,
    pub runner: Runner,
    /// Showing made-up agents (`TREK_AGENT_UPDATES=mock`): nothing is checked for real.
    pub mock: bool,
    /// `found` is the cache of an earlier launch, not yet checked again: the agents may have
    /// been updated or reinstalled some other way meanwhile, so no update starts on it (with
    /// what may be another install's command) until a check of this launch is in.
    pub stale: bool,
    /// The row whose update output is open under it.
    pub output_open: Option<String>,
    /// Threads with messages held while their agent updated: those go once it's done. Others'
    /// held follow-ups (of a turn that failed off screen) aren't the update's to send, nor are
    /// those queued ahead of the held messages: how many there were is kept with the thread.
    pub held: HashMap<String, usize>,
    /// Titles asked for while Claude Code (which writes them) updated, and whether to announce.
    pub titles: Vec<(String, bool)>,
}

/// The ways `TREK_AGENT_UPDATES` sets the feature up for design review and end-to-end checks.
fn mode() -> Option<String> {
    std::env::var("TREK_AGENT_UPDATES")
        .ok()
        .map(|v| v.trim().to_string())
}

impl AgentUpdates {
    /// As a launch starts it: the cached last check, or what `TREK_AGENT_UPDATES` asks for.
    pub fn at_launch() -> Self {
        let mode = mode();
        if mode.as_deref() == Some("mock") {
            let mut found = trek_core::agent_update::mock_versions();
            // With the mock agent on, it has an update out too: a `mock:long` turn shows an update
            // waiting for it.
            if std::env::var_os("TREK_MOCK_AGENT").is_some() {
                found.push(mock_agent_row());
            }
            // On Windows, one whose package manager runs as an administrator, as Chocolatey's does.
            if cfg!(windows) {
                found.push(mock_admin_row());
            }
            return Self {
                found,
                checked_at: trek_core::store::now_ms(),
                runner: Runner::Mock,
                mock: true,
                output_open: open_output(),
                ..Default::default()
            };
        }
        let snapshot = trek_core::agent_update::Snapshot::load();
        let runner = if mode.as_deref() == Some("dry-run") {
            Runner::DryRun
        } else {
            Runner::Real
        };
        let stale = !snapshot.agents.is_empty();
        Self {
            found: snapshot.agents,
            checked_at: snapshot.checked_at,
            runner,
            stale,
            output_open: open_output(),
            ..Default::default()
        }
    }

    /// A pretend run (dry run or the made-up agents): nothing it reports was installed.
    pub fn pretend(&self) -> bool {
        matches!(self.runner, Runner::DryRun | Runner::Mock)
    }

    /// `TREK_AGENT_UPDATES_START=1` with a dry run: "Update all" as soon as there's something to
    /// update, so a pretend update can be watched end to end without a click. Never with the
    /// real runner.
    pub fn start_at_launch(&self) -> bool {
        self.pretend() && std::env::var_os("TREK_AGENT_UPDATES_START").is_some()
    }

    /// A background check is due: on, none running, and the last one 12 hours ago or more.
    pub fn due(&self, enabled: bool, now: i64) -> bool {
        enabled
            && !self.checking
            && !self.mock
            && (self.checked_at == 0 || now - self.checked_at >= CHECK_EVERY_MS)
    }

    pub fn job(&self, id: &str) -> Option<&Job> {
        self.jobs.get(id)
    }

    /// The agent (`AgentId::key()`) row `id` belongs to.
    pub fn agent_of(&self, id: &str) -> Option<&str> {
        self.found
            .iter()
            .find(|v| v.id == id)
            .map(|v| v.agent.as_str())
    }

    /// The rows the updates card lists: those with an update out, and those whose update is
    /// under way or just finished (so how it went stays readable).
    pub fn listed(&self) -> Vec<&AgentVersion> {
        self.found
            .iter()
            .filter(|v| v.update_available() || self.jobs.contains_key(&v.id))
            .collect()
    }

    /// Updates out that haven't been installed: the sidebar badge's count.
    pub fn pending(&self) -> usize {
        self.found
            .iter()
            .filter(|v| {
                v.update_available() && !matches!(self.jobs.get(&v.id), Some(Job::Updated { .. }))
            })
            .count()
    }

    /// The rows an "Update all" would update.
    pub fn updatable(&self) -> Vec<String> {
        self.found
            .iter()
            .filter(|v| {
                v.update_available()
                    && matches!(self.jobs.get(&v.id), None | Some(Job::Failed { .. }))
            })
            .map(|v| v.id.clone())
            .collect()
    }

    /// Ask for row `id`'s update; `false` when there's none to install, or it's already asked for.
    pub fn request(&mut self, id: &str) -> bool {
        let ready = self
            .found
            .iter()
            .any(|v| v.id == id && v.update_available());
        if !ready
            || matches!(
                self.jobs.get(id),
                Some(Job::Queued | Job::Running | Job::Updated { .. })
            )
        {
            return false;
        }
        self.jobs.insert(id.to_string(), Job::Queued);
        self.order.retain(|a| a != id);
        self.order.push(id.to_string());
        true
    }

    /// Queued updates whose row a check no longer lists (the agent was uninstalled): there's
    /// nothing left to update.
    pub fn drop_orphans(&mut self) {
        let gone: Vec<String> = self
            .jobs
            .iter()
            .filter(|(id, j)| **j == Job::Queued && self.agent_of(id).is_none())
            .map(|(id, _)| id.clone())
            .collect();
        for id in gone {
            self.jobs.remove(&id);
            self.order.retain(|a| *a != id);
        }
    }

    /// The next updates to start, if any can start now, skipping agents with a turn or background
    /// work running (`busy`, given an agent key). One at a time (package managers lock their
    /// folders), in the order asked; those run as an administrator last, all of them together
    /// (one script, so Windows asks once), once no other can start.
    pub fn next(&self, busy: impl Fn(&str) -> bool) -> Option<Vec<String>> {
        if self.running() || self.stale {
            return None;
        }
        let ready = |id: &&String| {
            self.jobs.get(*id) == Some(&Job::Queued) && !self.agent_of(id).is_some_and(&busy)
        };
        if let Some(id) = self
            .order
            .iter()
            .filter(ready)
            .find(|id| !self.elevated(id))
        {
            return Some(vec![id.clone()]);
        }
        let batch: Vec<String> = self.order.iter().filter(ready).cloned().collect();
        (!batch.is_empty()).then_some(batch)
    }

    /// Row `id`'s update runs as an administrator: Windows asks to allow it.
    pub fn elevated(&self, id: &str) -> bool {
        self.found
            .iter()
            .any(|v| v.id == id && v.command.as_ref().is_some_and(|c| c.elevated))
    }

    pub fn start(&mut self, id: &str) -> Option<AgentVersion> {
        let v = self.found.iter().find(|v| v.id == id)?.clone();
        self.jobs.insert(id.to_string(), Job::Running);
        Some(v)
    }

    /// Note how row `id`'s update went; once it's in, it counts as at its new version.
    pub fn finish(&mut self, id: &str, outcome: Outcome) {
        self.order.retain(|a| a != id);
        let job = match outcome {
            Outcome::Updated { version, output } => {
                let v = self.found.iter_mut().find(|v| v.id == id);
                let from = v.and_then(|v| v.installed.replace(version.clone()));
                Job::Updated {
                    from,
                    to: version,
                    output,
                }
            }
            Outcome::Failed { summary, output } => Job::Failed { summary, output },
        };
        self.jobs.insert(id.to_string(), job);
    }

    pub fn queued(&self) -> bool {
        self.jobs.values().any(|j| *j == Job::Queued)
    }

    /// Some update is asked for whose agent (given by key) passes `f`.
    pub fn queued_where(&self, f: impl Fn(&str) -> bool) -> bool {
        self.jobs
            .iter()
            .any(|(id, j)| *j == Job::Queued && self.agent_of(id).is_some_and(&f))
    }

    pub fn running(&self) -> bool {
        self.jobs.values().any(|j| *j == Job::Running)
    }

    /// One of `agent`'s CLIs (or its adapter) is being replaced right now: none of its sessions
    /// may start, and no message goes to it, until that's done.
    pub fn updating(&self, agent: &str) -> bool {
        self.jobs
            .iter()
            .any(|(id, j)| *j == Job::Running && self.agent_of(id) == Some(agent))
    }

    /// A check came back with `fresh`. Feeds it couldn't reach keep what the last check found;
    /// finished updates are let go (the check now says where they stand), others carry on.
    pub fn checked(&mut self, mut fresh: Vec<AgentVersion>, now: i64) {
        trek_core::agent_update::carry_over(&mut fresh, &self.found);
        // An update under way outlives the check: its row keeps the versions it started from,
        // even when the check missed it (its binary is briefly gone while it's replaced).
        for old in self
            .found
            .iter()
            .filter(|o| matches!(self.jobs.get(&o.id), Some(Job::Running)))
        {
            match fresh.iter_mut().find(|v| v.id == old.id) {
                Some(v) => *v = old.clone(),
                None => fresh.push(old.clone()),
            }
        }
        // Queued ones run on what this check found (how it's installed now, and so the command
        // that updates it), or not at all if there's nothing to install anymore.
        self.jobs.retain(|id, j| match j {
            Job::Running => true,
            Job::Queued => fresh.iter().any(|v| v.id == *id && v.update_available()),
            _ => false,
        });
        self.order.retain(|id| self.jobs.contains_key(id));
        self.found = fresh;
        self.checked_at = now;
        self.checking = false;
        self.stale = false;
    }

    /// What the last check couldn't compare, for Settings: "Couldn't check Codex and Grok:
    /// offline, or the release feed didn't answer." `None` when every agent was compared. A row
    /// whose newest version is the one an earlier check found (`carry_over`: this one couldn't
    /// reach its feed) wasn't compared either, whatever it shows.
    pub fn unchecked_note(&self) -> Option<String> {
        let missed: Vec<&AgentVersion> = self
            .found
            .iter()
            .filter(|v| (!v.compared() || v.error.is_some()) && !self.jobs.contains_key(&v.id))
            .collect();
        if missed.is_empty() {
            return None;
        }
        let names: Vec<&str> = missed.iter().map(|v| v.name.as_str()).collect();
        let names = and_list(&names);
        // One reason for all of them reads as one ("offline"); several are each the row's own.
        let first = missed.iter().find_map(|v| v.error.as_ref());
        Some(match first {
            Some(e) if missed.iter().all(|v| v.error.as_ref() == Some(e)) => t!(
                "agent-updates-unchecked-why",
                names = names,
                why = lower_first(e.shown().trim_end_matches('.'))
            ),
            _ if missed.iter().all(|v| v.installed.is_none()) => t!(
                "agent-updates-unchecked-version",
                names = names,
                count = missed.len()
            ),
            _ => t!("agent-updates-unchecked", names = names),
        })
    }
}

/// An agent on this computer that the checks don't cover, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotChecked {
    /// One the user added by its own command: theirs to keep up to date.
    OwnCommand(String),
    /// A CLI Trek found but couldn't tell how it was installed (a package manager it doesn't
    /// know, a package of another name), so there's nowhere to ask and no way to update it.
    Unknown(String),
    /// One added from the ACP Registry since the last check: the next one compares it.
    NotYet(String),
}

/// Settings' line under "Check for agent updates": when Trek last looked and what it found,
/// never "up to date" about an agent it didn't compare (`unchecked_note`) or doesn't check
/// (`not_checked`). `ago` is when, in words ("just now", "2 hours ago").
pub fn summary(u: &AgentUpdates, not_checked: &[NotChecked], ago: &str) -> String {
    if u.checking {
        return t!("agent-updates-checking");
    }
    if u.checked_at == 0 {
        return t!("agent-updates-never-checked");
    }
    let missed = u.unchecked_note();
    let names = |want: fn(&NotChecked) -> Option<&String>| -> Vec<&str> {
        not_checked
            .iter()
            .filter_map(want)
            .map(String::as_str)
            .collect()
    };
    let own = names(|n| match n {
        NotChecked::OwnCommand(name) => Some(name),
        _ => None,
    });
    let unknown = names(|n| match n {
        NotChecked::Unknown(name) => Some(name),
        _ => None,
    });
    let not_yet = names(|n| match n {
        NotChecked::NotYet(name) => Some(name),
        _ => None,
    });
    let all_covered = own.is_empty() && unknown.is_empty() && not_yet.is_empty();
    let mut said = vec![match (&missed, u.listed().is_empty(), all_covered) {
        (None, true, true) => t!("agent-updates-checked-current", ago = ago),
        (None, true, false) => t!("agent-updates-checked-current-some", ago = ago),
        _ => t!("agent-updates-checked", ago = ago),
    }];
    said.extend(missed);
    if !own.is_empty() {
        said.push(t!(
            "agent-updates-own-command",
            names = and_list(&own),
            count = own.len()
        ));
    }
    if !not_yet.is_empty() {
        said.push(t!(
            "agent-updates-not-yet",
            names = and_list(&not_yet),
            count = not_yet.len()
        ));
    }
    if !unknown.is_empty() {
        said.push(t!(
            "agent-updates-unknown",
            names = and_list(&unknown),
            count = unknown.len()
        ));
    }
    said.join(" ")
}

/// The agents on this computer the checks don't cover: those the user added by a command of
/// their own, and CLIs Trek found that no check's row is for (installed a way Trek can't tell).
/// Nothing about the CLIs until a check of this launch is in: an earlier launch's rows may be
/// another install's.
pub fn not_checked(ws: &Workspace) -> Vec<NotChecked> {
    let u = &ws.agent_updates;
    let mut out: Vec<NotChecked> = ws
        .settings
        .added_agents
        .iter()
        .filter_map(|a| match a.source {
            trek_core::registry::AgentSource::Command => {
                Some(NotChecked::OwnCommand(a.name.clone()))
            }
            // Added since the check that's shown (or before any): it isn't among its rows.
            trek_core::registry::AgentSource::Registry
                if !u.mock
                    && !u
                        .found
                        .iter()
                        .any(|v| v.agent == AgentId::Acp(a.id.clone()).key()) =>
            {
                Some(NotChecked::NotYet(a.name.clone()))
            }
            trek_core::registry::AgentSource::Registry => None,
        })
        .collect();
    if u.checked_at == 0 || u.stale || u.mock {
        return out;
    }
    out.extend(
        ws.agents
            .iter()
            .filter(|a| a.availability != trek_core::detect::Availability::NotInstalled)
            .filter(|a| match &a.agent {
                AgentId::Direct(_) => false,
                AgentId::Acp(_) => !crate::workspace::is_added(&a.agent),
                _ => true,
            })
            // Grok Build's row is under the id that's shown.
            .filter(|a| !ws.second_grok_build(&a.agent))
            .filter(|a| !u.found.iter().any(|v| v.agent == a.agent.key()))
            .map(|a| NotChecked::Unknown(a.name.clone())),
    );
    out
}

/// "A", "A and B", "A, B and C".
pub(crate) fn and_list(names: &[&str]) -> String {
    match names {
        [] => String::new(),
        [one] => one.to_string(),
        [rest @ .., last] => t!("notice-and", first = rest.join(", "), last = *last),
    }
}

/// `TREK_OPEN_AGENT_UPDATES=<row>` (rather than `1`) opens that row's output once it has one,
/// for design review of a failure.
fn open_output() -> Option<String> {
    std::env::var("TREK_OPEN_AGENT_UPDATES")
        .ok()
        .filter(|v| !v.is_empty() && v != "1")
}

fn lower_first(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        // "Offline, or …" reads on after a colon; a URL or a name ("Its vendor …") too.
        Some(f) if c.clone().next().is_some_and(|n| n.is_lowercase()) => {
            f.to_lowercase().chain(c).collect()
        }
        _ => s.to_string(),
    }
}

/// The mock agent with an update out (`TREK_AGENT_UPDATES=mock` with `TREK_MOCK_AGENT`, and
/// tests): its turns are what an update waits for.
pub fn mock_agent_row() -> AgentVersion {
    AgentVersion {
        id: "mock".into(),
        agent: AgentId::Direct("mock".into()).key(),
        name: "Mock agent".into(),
        binary: "/usr/local/bin/mock".into(),
        installed: Some("1.0.0".into()),
        latest: Some("1.1.0".into()),
        install: trek_core::agent_update::Install::Native,
        command: Some(trek_core::agent_update::UpdateCommand::new(
            "/usr/local/bin/mock",
            &["update"],
        )),
        error: None,
    }
}

/// A made-up Chocolatey install, upgraded as an administrator (`TREK_AGENT_UPDATES=mock` on
/// Windows), for design review of how such a row reads.
pub fn mock_admin_row() -> AgentVersion {
    AgentVersion {
        id: "droid".into(),
        agent: "droid".into(),
        name: AgentId::from_key("droid").display_name(),
        binary: r"C:\ProgramData\chocolatey\bin\droid.exe".into(),
        installed: Some("0.233.0".into()),
        latest: Some("0.237.0".into()),
        install: trek_core::agent_update::Install::Chocolatey {
            package: "droid".into(),
        },
        command: Some(
            trek_core::agent_update::UpdateCommand::new("choco", &["upgrade", "droid", "-y"])
                .as_admin(),
        ),
        error: None,
    }
}

/// What a row says under its name, and whether it's a failure: how it's installed (and that
/// Windows will ask, for an update run as an administrator), or how its update goes.
pub fn detail(
    v: &AgentVersion,
    job: Option<&Job>,
    hold: Option<Hold>,
    stale: bool,
) -> (String, bool) {
    let agent = AgentId::from_key(&v.agent);
    let shown = v
        .command
        .as_ref()
        .map(|c| c.said().shown().into_owned())
        .unwrap_or_default();
    let admin = v.command.as_ref().is_some_and(|c| c.elevated);
    let registry = matches!(v.install, trek_core::agent_update::Install::Registry { .. });
    let via = match v.install {
        trek_core::agent_update::Install::Native => t!("agent-update-via-installer"),
        trek_core::agent_update::Install::Registry { .. } => t!("agent-update-via-registry"),
        ref i => t!("agent-update-via", source = i.label()),
    };
    let line = match job {
        None if admin => t!("agent-update-via-admin", via = via),
        None => via,
        Some(Job::Running) if registry => t!(
            "agent-update-installing",
            new = v
                .latest
                .clone()
                .unwrap_or_else(|| t!("agent-update-new-version")),
            old = v
                .installed
                .clone()
                .unwrap_or_else(|| t!("agent-update-version-in-use"))
        ),
        Some(Job::Queued) if stale => t!("agent-update-checks-first"),
        Some(Job::Queued) if hold == Some(Hold::Turn) => {
            t!("agent-update-waits-turn", agent = agent.display_name())
        }
        Some(Job::Queued) if hold == Some(Hold::Background) => t!(
            "agent-update-waits-background",
            agent = agent.display_name()
        ),
        Some(Job::Queued) => t!("agent-update-next"),
        Some(Job::Running) if admin => t!("agent-update-running-admin", command = shown),
        Some(Job::Running) => t!("agent-update-running", command = shown),
        Some(Job::Updated { .. }) => t!("agent-update-new-sessions"),
        Some(Job::Failed { summary, .. }) => return (summary.shown().into_owned(), true),
    };
    (line, false)
}

/// The card's footer line, as MonoCode puts it.
pub fn why() -> String {
    t!("agent-updates-why")
}

/// One row per agent with an update out (or one under way): logo, name, installed → latest,
/// and what can be done. `ws` acts on clicks.
pub fn rows(ws: &Entity<Workspace>, cx: &App) -> Vec<AnyElement> {
    let w = ws.read(cx);
    let u = &w.agent_updates;
    u.listed()
        .into_iter()
        .map(|v| {
            row(
                ws,
                v,
                u.job(&v.id),
                w.agent_hold(&v.agent),
                u.stale,
                u.output_open.as_deref() == Some(v.id.as_str()),
                cx,
            )
        })
        .collect()
}

fn row(
    ws: &Entity<Workspace>,
    v: &AgentVersion,
    job: Option<&Job>,
    hold: Option<Hold>,
    stale: bool,
    open: bool,
    cx: &App,
) -> AnyElement {
    let theme = cx.theme();
    let muted = theme.muted_foreground;
    let agent = AgentId::from_key(&v.agent);
    let key = v.id.clone();
    let shown = v
        .command
        .as_ref()
        .map(|c| c.said().shown().into_owned())
        .unwrap_or_default();
    let versions = match job {
        Some(Job::Updated {
            from: Some(from),
            to,
            ..
        }) => format!("{from} → {to}"),
        Some(Job::Updated { to, .. }) => to.clone(),
        _ => format!(
            "{} → {}",
            v.installed.as_deref().unwrap_or("?"),
            v.latest.as_deref().unwrap_or("?")
        ),
    };
    // What the row says under the name.
    let admin = v.command.as_ref().is_some_and(|c| c.elevated);
    let (detail, failed) = detail(v, job, hold, stale);
    let tone = if failed {
        crate::palette::red(cx)
    } else {
        muted
    };
    let output = match job {
        Some(Job::Updated { output, .. } | Job::Failed { output, .. })
            if !output.trim().is_empty() =>
        {
            Some(output.clone())
        }
        _ => None,
    };
    let update = {
        let (ws, key) = (ws.clone(), key.clone());
        move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
            ws.update(cx, |ws, cx| ws.update_agent(&key, cx))
        }
    };
    let runs = if matches!(v.install, trek_core::agent_update::Install::Registry { .. }) {
        t!("agent-update-registry-tip")
    } else if admin {
        t!("agent-update-admin-tip", command = shown)
    } else {
        t!("agent-update-tip", command = shown)
    };
    let control = match job {
        None | Some(Job::Failed { .. }) => {
            Button::new(SharedString::from(format!("agent-update-{key}")))
                .small()
                .outline()
                .label(if job.is_some() {
                    t!("sidebar-retry")
                } else {
                    t!("agent-update-install")
                })
                .tooltip(SharedString::from(runs))
                .on_click(update)
                .into_any_element()
        }
        Some(Job::Running) => h_flex()
            .id(SharedString::from(format!("agent-updating-{key}")))
            .test_support()
            .h(px(24.))
            .px(px(8.))
            .gap(px(6.))
            .rounded(px(fluent::control(radius::CONTROL)))
            .bg(theme.foreground.opacity(0.05))
            .text_size(px(text::BODY))
            .child(Spinner::new().xsmall().color(muted))
            .child(t!("agent-update-updating"))
            .into_any_element(),
        Some(Job::Queued) => h_flex()
            .id(SharedString::from(format!("agent-update-waiting-{key}")))
            .test_support()
            .h(px(24.))
            .px(px(8.))
            .gap(px(6.))
            .rounded(px(fluent::control(radius::CONTROL)))
            .bg(theme.foreground.opacity(0.05))
            .text_size(px(text::BODY))
            .text_color(muted)
            .child(Icon::new(crate::assets::Lucide::Clock).xsmall())
            .child(if hold.is_some() && !stale {
                t!("sidebar-waiting")
            } else {
                t!("ide-chat-queued")
            })
            .into_any_element(),
        Some(Job::Updated { .. }) => h_flex()
            .id(SharedString::from(format!("agent-updated-{key}")))
            .test_support()
            .h(px(24.))
            .px(px(4.))
            .gap(px(6.))
            .text_size(px(text::BODY))
            .child(
                Icon::new(IconName::Check)
                    .xsmall()
                    .text_color(crate::palette::emerald(cx)),
            )
            .child(t!("agent-update-updated"))
            .into_any_element(),
    };
    let toggle = output.as_ref().map(|_| {
        let (ws, key) = (ws.clone(), key.clone());
        div()
            .id(SharedString::from(format!("agent-update-output-{key}")))
            .test_support()
            .flex_none()
            .cursor_pointer()
            .text_color(muted)
            .hover(|s| s.text_color(theme.foreground))
            .child(if open {
                t!("agent-update-hide-output")
            } else {
                t!("agent-update-show-output")
            })
            .on_click(move |_, _, cx| {
                ws.update(cx, |ws, cx| {
                    let u = &mut ws.agent_updates;
                    u.output_open = if u.output_open.as_deref() == Some(key.as_str()) {
                        None
                    } else {
                        Some(key.clone())
                    };
                    cx.notify();
                })
            })
    });
    v_flex()
        .id(SharedString::from(format!("agent-update-row-{key}")))
        .test_support()
        .w_full()
        .py(px(8.))
        .gap(px(4.))
        .child(
            h_flex()
                .w_full()
                .gap(px(12.))
                .child(crate::ui::agent_logo(&agent, px(20.), cx))
                // A long name or version string gives way (truncated, its whole in the
                // tooltip) before the control does: that stays inside the card at its size.
                .child(
                    div()
                        .id(SharedString::from(format!("agent-update-name-{key}")))
                        .flex_1()
                        .min_w(px(56.))
                        .text_size(px(text::TITLE))
                        .font_weight(FontWeight::MEDIUM)
                        .truncate()
                        .tooltip({
                            let name = SharedString::from(v.name.clone());
                            move |window, cx| {
                                gpui_kit::component::tooltip::Tooltip::new(name.clone())
                                    .build(window, cx)
                            }
                        })
                        .child(v.name.clone()),
                )
                .child(
                    div()
                        .id(SharedString::from(format!("agent-update-versions-{key}")))
                        .flex_shrink(1.)
                        .min_w_0()
                        .truncate()
                        .font_family(theme.mono_font_family.clone())
                        .text_size(px(text::LABEL))
                        .text_color(muted)
                        .tooltip({
                            let versions = SharedString::from(versions.clone());
                            move |window, cx| {
                                gpui_kit::component::tooltip::Tooltip::new(versions.clone())
                                    .build(window, cx)
                            }
                        })
                        .child(versions),
                )
                .child(
                    h_flex()
                        .flex_none()
                        .min_w(px(86.))
                        .justify_end()
                        .child(control),
                ),
        )
        // Under the name, the width of the row: how it's installed, or how its update goes.
        .child(
            h_flex()
                .pl(px(32.))
                .gap(px(8.))
                .text_size(px(text::LABEL))
                // Wraps: a failure's reason and the command running are read in full.
                .items_start()
                .child(div().flex_1().min_w_0().text_color(tone).child(detail))
                .children(toggle),
        )
        .when_some(output.filter(|_| open), |el, out| {
            el.child(
                div()
                    .id(SharedString::from(format!("agent-update-log-{key}")))
                    .test_support()
                    // Part of the row, under its name: a rule, not a box in the card.
                    .ml(px(32.))
                    .mt(px(4.))
                    .max_h(px(160.))
                    .overflow_y_scroll()
                    .pl(px(12.))
                    .py(px(2.))
                    .border_l_1()
                    .border_color(theme.border)
                    .font_family(theme.mono_font_family.clone())
                    .text_size(px(text::LABEL))
                    .line_height(relative(1.5))
                    .text_color(theme.foreground.opacity(0.8))
                    .child(out),
            )
        })
        .into_any_element()
}

/// "Update all", while there's an update to install (or retry): the card's one action, as
/// MonoCode's has, even when it's a single agent's.
pub fn update_all(ws: &Entity<Workspace>, cx: &App) -> Option<AnyElement> {
    let n = ws.read(cx).agent_updates.updatable().len();
    let ws = ws.clone();
    (n > 0).then(|| {
        Button::new("agent-updates-all")
            .small()
            .primary()
            .label(t!("agent-updates-all"))
            .on_click(move |_, _, cx| ws.update(cx, |ws, cx| ws.update_all_agents(cx)))
            .into_any_element()
    })
}

/// The card's width, when the window has room for it.
pub const CARD_W: f32 = 420.;

/// The sidebar's card: the rows between hairlines, why it matters, and "Update all". Narrower
/// than [`CARD_W`] in a window that hasn't room for it (`window` is its width).
pub fn card(ws: &Entity<Workspace>, window: Pixels, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let u = &ws.read(cx).agent_updates;
    let title = if u.pending() > 0 {
        t!("agent-updates-available")
    } else {
        t!("agent-updates-title")
    };
    let line = theme.foreground.opacity(0.07);
    crate::ui::menu_surface(cx)
        .id("agent-updates-card")
        .test_support()
        .w(px(CARD_W))
        .max_w((window - px(24.)).max(px(240.)))
        .p(px(0.))
        .child(
            h_flex()
                .px(px(16.))
                .pt(px(12.))
                .pb(px(8.))
                .gap(px(8.))
                .child(
                    div()
                        .flex_1()
                        .text_size(px(text::TITLE))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(title),
                )
                .when(u.checking, |el| {
                    el.child(Spinner::new().xsmall().color(theme.muted_foreground))
                }),
        )
        .child(
            v_flex()
                .px(px(16.))
                .border_t_1()
                .border_color(line)
                .children(rows(ws, cx).into_iter().enumerate().map(|(i, r)| {
                    div()
                        .when(i > 0, |el| el.border_t_1().border_color(line))
                        .child(r)
                })),
        )
        .child(
            h_flex()
                .px(px(16.))
                .py(px(12.))
                .gap(px(12.))
                .border_t_1()
                .border_color(line)
                // The line wraps (or the button would be pushed out past the card's edge in a
                // wide font, as Console's monospace is); the button keeps its size.
                .items_center()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(px(text::BODY))
                        .text_color(theme.muted_foreground)
                        .child(why()),
                )
                .children(update_all(ws, cx).map(|b| div().flex_none().child(b))),
        )
        .into_any_element()
}

/// The footer pill's count: updates out, or one under way. With checks off, cached finds
/// (which nothing refreshes) don't badge; updates asked for still show until they're done.
pub fn badge(u: &AgentUpdates, enabled: bool) -> Option<(usize, bool)> {
    let pending = if enabled { u.pending() } else { 0 };
    (pending > 0 || u.running() || u.queued()).then_some((pending, u.running()))
}

#[cfg(test)]
mod tests {
    // Not `super::*`: the gpui glob import brings its own `test` attribute.
    use super::{AgentUpdates, Job, badge, detail, mock_admin_row};
    use crate::workspace::Hold;
    use trek_core::agent_update::{
        AgentVersion, CHECK_EVERY_MS, Install, Outcome, UpdateCommand, mock_versions,
    };
    use trek_i18n::Said;

    fn updates() -> AgentUpdates {
        AgentUpdates {
            found: mock_versions(),
            ..Default::default()
        }
    }

    /// What `next` gives to start: these rows, together.
    fn batch(ids: &[&str]) -> Option<Vec<String>> {
        Some(ids.iter().map(|id| id.to_string()).collect())
    }

    /// A row like `of`, as `id`, upgraded as an administrator.
    fn admin(of: &AgentVersion, id: &str) -> AgentVersion {
        AgentVersion {
            id: id.into(),
            command: Some(UpdateCommand::new("choco", &["upgrade", id, "-y"]).as_admin()),
            install: Install::Chocolatey { package: id.into() },
            ..of.clone()
        }
    }

    #[test]
    fn updates_run_as_an_administrator_go_last_and_together() {
        let mut u = updates();
        let codex = u.found[0].clone();
        u.found.insert(0, admin(&codex, "codex-choco"));
        u.found.push(admin(&codex, "codex-scoop"));
        // None is left to the user: Update all asks for every row.
        assert_eq!(
            u.updatable(),
            ["codex-choco", "codex", "opencode", "pi", "codex-scoop"]
        );
        for id in u.updatable() {
            assert!(u.request(&id));
        }
        assert!(u.elevated("codex-choco") && !u.elevated("codex"));
        // The others first, one at a time, in the order asked, whatever their place.
        for id in ["codex", "opencode", "pi"] {
            assert_eq!(u.next(|_| false), batch(&[id]));
            u.start(id);
            assert_eq!(u.next(|_| false), None, "one at a time");
            u.finish(
                id,
                Outcome::Updated {
                    version: "9.9.9".into(),
                    output: String::new(),
                },
            );
        }
        // Then those Windows asks for, all at once: one prompt.
        assert_eq!(u.next(|_| false), batch(&["codex-choco", "codex-scoop"]));
        // One that's busy waits for a batch of its own; another can still go now.
        let mut u2 = AgentUpdates {
            found: vec![
                admin(&codex, "a"),
                AgentVersion {
                    agent: "opencode".into(),
                    ..admin(&codex, "b")
                },
            ],
            ..Default::default()
        };
        assert!(u2.request("a") && u2.request("b"));
        assert_eq!(u2.next(|agent| agent == "codex"), batch(&["b"]));
        // A non-elevated update waiting on a turn doesn't hold the batch back.
        let mut u3 = updates();
        u3.found.push(admin(&u3.found[1].clone(), "opencode-choco"));
        assert!(u3.request("codex") && u3.request("opencode-choco"));
        assert_eq!(
            u3.next(|agent| agent == "codex"),
            batch(&["opencode-choco"])
        );
    }

    #[test]
    fn a_row_says_windows_will_ask_and_never_what_to_copy() {
        let row = mock_admin_row();
        assert_eq!(
            detail(&row, None, None, false),
            (
                "Via Chocolatey · Windows will ask to allow it".to_string(),
                false
            )
        );
        assert_eq!(
            detail(&row, Some(&Job::Running), None, false).0,
            "Running choco upgrade droid -y as an administrator"
        );
        // A prompt turned down and one nobody answered are each said as they are, on the row.
        for (summary, said) in [
            (
                trek_core::agent_update::declined(),
                "Windows didn't allow it (the prompt was cancelled).",
            ),
            (
                trek_core::agent_update::unanswered(),
                "Windows's prompt went unanswered for two minutes. Try Update again when you're at the computer.",
            ),
        ] {
            let failed = Job::Failed {
                summary,
                output: String::new(),
            };
            assert_eq!(
                detail(&row, Some(&failed), None, false),
                (said.to_string(), true)
            );
        }
        // The others read as before.
        let codex = &mock_versions()[0];
        assert_eq!(
            detail(codex, None, None, false),
            ("Via npm".to_string(), false)
        );
        assert_eq!(
            detail(codex, Some(&Job::Running), None, false).0,
            "Running npm install -g @openai/codex@latest"
        );
        assert_eq!(
            detail(codex, Some(&Job::Queued), Some(Hold::Turn), false).0,
            "Waits for Codex's turn to end"
        );
    }

    #[test]
    fn updates_wait_for_the_agents_turns_and_run_one_at_a_time() {
        let mut u = updates();
        assert_eq!(u.pending(), 3);
        assert_eq!(
            u.updatable(),
            ["codex", "opencode", "pi"],
            "rows go by their CLI"
        );
        for a in u.updatable() {
            assert!(u.request(&a));
        }
        assert!(!u.request("codex"), "asked once");
        assert!(!u.request("claude"), "nothing to install");
        // Codex is mid-turn: OpenCode goes first.
        let busy = |a: &str| a == "codex";
        assert_eq!(u.next(busy), batch(&["opencode"]));
        u.start("opencode");
        assert!(u.updating("opencode"));
        assert!(!u.updating("codex"));
        assert_eq!(u.next(busy), None, "one at a time");
        u.finish(
            "opencode",
            Outcome::Updated {
                version: "1.18.34".into(),
                output: String::new(),
            },
        );
        assert_eq!(
            u.job("opencode"),
            Some(&Job::Updated {
                from: Some("1.18.32".into()),
                to: "1.18.34".into(),
                output: String::new()
            })
        );
        assert_eq!(u.pending(), 2);
        assert_eq!(
            u.found
                .iter()
                .find(|v| v.agent == "opencode")
                .unwrap()
                .installed
                .as_deref(),
            Some("1.18.34")
        );
        assert_eq!(u.next(busy), batch(&["pi"]));
        u.start("pi");
        u.finish(
            "pi",
            Outcome::Failed {
                summary: "npm stopped with code 1.".into(),
                output: "EACCES".into(),
            },
        );
        // Codex still busy: it waits; once its turn ends, it's next.
        assert_eq!(u.next(busy), None);
        assert!(u.queued());
        assert_eq!(u.next(|_| false), batch(&["codex"]));
        // A failed one can be asked again (Codex is still asked for); an updated one is done.
        assert_eq!(u.updatable(), ["pi"]);
        assert!(u.request("pi"));
        assert!(!u.request("opencode"));
        // The card still lists the updated agent with how it went.
        assert_eq!(u.listed().len(), 3);
    }

    #[test]
    fn a_check_keeps_updates_under_way_and_lets_finished_ones_go() {
        let mut u = updates();
        u.request("codex");
        u.request("opencode");
        u.start("opencode");
        u.finish(
            "opencode",
            Outcome::Updated {
                version: "1.18.34".into(),
                output: String::new(),
            },
        );
        u.request("pi");
        u.start("pi");
        let mut fresh = mock_versions();
        fresh[1].installed = Some("1.18.34".into());
        fresh[2].installed = Some("9.9.9".into());
        u.checked(fresh, 1);
        assert_eq!(u.job("codex"), Some(&Job::Queued));
        assert_eq!(u.job("pi"), Some(&Job::Running));
        assert_eq!(
            u.found[2].installed.as_deref(),
            Some("0.99.2"),
            "its row stays as it started"
        );
        assert_eq!(u.job("opencode"), None);
        assert!(!u.found[1].update_available());
    }

    #[test]
    fn a_check_missing_an_agent_keeps_its_running_update_and_drops_its_queued_one() {
        let mut u = updates();
        u.request("codex");
        u.start("codex");
        u.request("pi");
        let fresh: Vec<_> = mock_versions()
            .into_iter()
            .filter(|v| v.id == "opencode")
            .collect();
        u.checked(fresh, 1);
        assert_eq!(u.job("codex"), Some(&Job::Running));
        assert!(
            u.found.iter().any(|v| v.id == "codex"),
            "its row is kept for it to finish on"
        );
        assert_eq!(u.job("pi"), None, "gone from this Mac: nothing to update");
        assert!(!u.queued());
        u.finish(
            "codex",
            Outcome::Updated {
                version: "0.160.0".into(),
                output: String::new(),
            },
        );
        assert!(!u.running());
    }

    #[test]
    fn a_cached_find_waits_for_this_launchs_check_and_runs_on_what_it_finds() {
        // An earlier launch's: Codex was an npm install then, OpenCode had an update out.
        let mut u = AgentUpdates {
            stale: true,
            ..updates()
        };
        assert!(u.request("codex") && u.request("opencode"));
        assert_eq!(u.next(|_| false), None, "nothing starts on the cache");
        // Meanwhile Codex moved to its own installer, and OpenCode was updated by hand.
        let mut fresh = mock_versions();
        fresh[0].install = Install::Native;
        fresh[0].command = Some(UpdateCommand::new(
            "/Users/me/.codex/bin/codex",
            &["update"],
        ));
        fresh[1].installed = Some("1.18.34".into());
        u.checked(fresh, 1);
        assert!(!u.stale);
        assert_eq!(u.job("opencode"), None, "nothing left to install");
        assert_eq!(u.next(|_| false), batch(&["codex"]));
        assert_eq!(
            u.start("codex").unwrap().command.unwrap().shown(),
            "codex update",
            "the command of the install that's there now"
        );
    }

    #[test]
    fn settings_says_what_a_check_couldnt_compare() {
        let mut u = updates();
        assert_eq!(u.unchecked_note(), None, "every agent compared");
        let offline = "Offline, or the release feed didn't answer";
        for v in u.found.iter_mut() {
            v.latest = None;
            v.error = Some(offline.into());
        }
        assert_eq!(
            u.unchecked_note().as_deref(),
            Some(
                "Couldn't check Codex, OpenCode and Pi: offline, or the release feed didn't answer."
            )
        );
        u.found[1].error =
            Some("https://formulae.brew.sh/api/formula/opencode.json answered 500".into());
        assert_eq!(
            u.unchecked_note().as_deref(),
            Some("Couldn't check Codex, OpenCode and Pi.")
        );
        let mut u = updates();
        u.found[0].installed = None;
        assert_eq!(
            u.unchecked_note().as_deref(),
            Some("Couldn't check Codex: it didn't say its version.")
        );
    }

    /// A registry install's row as a check makes it, at `installed` with the registry at `latest`.
    fn registry_row(installed: &str, latest: Option<&str>, error: Option<&str>) -> AgentVersion {
        AgentVersion {
            id: "registry:antigravity-acp".into(),
            agent: "acp:antigravity-acp".into(),
            name: "Google Antigravity".into(),
            binary: "/x/agy_acp_server.par".into(),
            installed: Some(installed.into()),
            latest: latest.map(String::from),
            install: Install::Registry {
                id: "antigravity-acp".into(),
                distribution: "binary".into(),
            },
            command: latest.map(|_| UpdateCommand {
                builtin: Some(trek_core::agent_update::Builtin::Registry),
                ..UpdateCommand::new("/x/agy_acp_server.par", &[])
            }),
            error: error.map(Said::from),
        }
    }

    #[test]
    fn the_summary_says_up_to_date_only_of_what_it_compared() {
        use super::{NotChecked, summary};
        let at = |found: Vec<AgentVersion>| AgentUpdates {
            found,
            checked_at: 1,
            ..Default::default()
        };
        let mut current = mock_versions();
        for v in &mut current {
            v.installed = v.latest.clone();
        }
        // Everything compared and current.
        let mut all = current.clone();
        all.push(registry_row("1.5.0", Some("1.5.0"), None));
        assert_eq!(
            summary(&at(all.clone()), &[], "just now"),
            "Checked just now: every agent is up to date."
        );
        // A registry agent behind: no "up to date", the card lists it.
        let mut behind = current.clone();
        behind.push(registry_row("1.3.0", Some("1.5.0"), None));
        let u = at(behind);
        assert_eq!(u.updatable(), ["registry:antigravity-acp"]);
        assert_eq!(summary(&u, &[], "just now"), "Checked just now.");
        // The registry couldn't be reached: said, never "up to date".
        let mut offline = current.clone();
        offline.push(registry_row(
            "1.3.0",
            None,
            Some("Couldn't reach the ACP Registry"),
        ));
        assert_eq!(
            summary(&at(offline), &[], "2 hours ago"),
            "Checked 2 hours ago. Couldn't check Google Antigravity: couldn't reach the ACP Registry."
        );
        // Its newest version carried over from the check before isn't this check's: still said.
        let mut carried = current.clone();
        carried.push(registry_row(
            "1.5.0",
            Some("1.5.0"),
            Some("Couldn't reach the ACP Registry"),
        ));
        assert!(
            summary(&at(carried), &[], "just now").contains("Couldn't check Google Antigravity")
        );
        // Agents of the user's own command, and CLIs Trek can't place, aren't checked: said so.
        let own = [NotChecked::OwnCommand("My Agent".into())];
        assert_eq!(
            summary(&at(all.clone()), &own, "just now"),
            "Checked just now: every agent Trek checks is up to date. My Agent runs your own command, which Trek doesn't check."
        );
        let both = [
            NotChecked::OwnCommand("My Agent".into()),
            NotChecked::OwnCommand("Bot".into()),
            NotChecked::Unknown("Goose".into()),
        ];
        assert_eq!(
            summary(&at(all), &both, "just now"),
            "Checked just now: every agent Trek checks is up to date. My Agent and Bot run your own commands, which Trek doesn't check. Trek can't tell how Goose was installed, so it doesn't check it."
        );
        // Before any check, and while one runs.
        let new = [NotChecked::NotYet("Stand-in Agent".into())];
        assert_eq!(
            summary(&at(current.clone()), &new, "just now"),
            "Checked just now: every agent Trek checks is up to date. Stand-in Agent hasn't been checked yet: Check now compares it."
        );
        assert_eq!(
            summary(&AgentUpdates::default(), &own, "x"),
            "Not checked yet."
        );
        let checking = AgentUpdates {
            checking: true,
            checked_at: 1,
            ..Default::default()
        };
        assert_eq!(summary(&checking, &[], "x"), "Checking now…");
    }

    #[test]
    fn a_registry_rows_update_says_what_trek_does() {
        let row = registry_row("1.3.0", Some("1.5.0"), None);
        assert_eq!(
            detail(&row, None, None, false),
            ("Via the ACP Registry".to_string(), false)
        );
        assert_eq!(
            detail(&row, Some(&Job::Running), None, false).0,
            "Installing 1.5.0 beside 1.3.0, then starting it once to check it"
        );
    }

    #[test]
    fn checks_come_every_twelve_hours_when_on() {
        let u = AgentUpdates {
            checked_at: 1_000,
            ..Default::default()
        };
        assert!(!u.due(true, 1_000 + CHECK_EVERY_MS - 1));
        assert!(u.due(true, 1_000 + CHECK_EVERY_MS));
        assert!(!u.due(false, 1_000 + CHECK_EVERY_MS));
        assert!(AgentUpdates::default().due(true, 5), "never checked");
        let checking = AgentUpdates {
            checking: true,
            ..Default::default()
        };
        assert!(!checking.due(true, i64::MAX));
    }

    #[test]
    fn with_checks_off_only_updates_asked_for_badge() {
        let mut u = updates();
        assert_eq!(badge(&u, true), Some((3, false)));
        assert_eq!(
            badge(&u, false),
            None,
            "the last check's finds aren't fresh"
        );
        u.request("codex");
        assert_eq!(
            badge(&u, false),
            Some((0, false)),
            "asked for: it shows until it's done"
        );
        u.start("codex");
        assert_eq!(badge(&u, false), Some((0, true)));
        assert_eq!(badge(&u, true), Some((3, true)));
    }
}
