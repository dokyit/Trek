//! A project's own Claude Code setup (`trek_core::project_config`): what it would run or change,
//! asked about once per project on a card over the composer (`crate::project_setup`) and in
//! Settings › Project.
//!
//! The answer holds in the driver, which looks for itself as each session starts
//! (`trek_agents::claude`): nothing here is waited for. This side asks, keeps the answer, and has
//! sessions that began before it start again.

use super::{Route, Scope, SettingsPage, Workspace, WorkspaceEvent};
use gpui_kit::Context;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use trek_agents::Command;
use trek_core::AgentId;
use trek_core::project_config::{self, Loads, Part, ProjectConfig, Standing, Yes};
use trek_core::store::Thread;
use trek_i18n::{Said, said};

/// What one folder's sessions find there, as last read.
#[derive(Debug, Clone, PartialEq)]
pub struct ProjectSetup {
    pub config: ProjectConfig,
    pub standing: Standing,
    /// How much of it a session that starts now has.
    pub loads: Loads,
    /// What a yes would change: only one that turns something on is offered.
    pub yes: Yes,
    /// The parts without a yes: what a question names.
    pub new: Vec<Part>,
    /// A yes counts somewhere in the project, if not here ([`project_config::Stand::any_yes`]).
    pub any_yes: bool,
}

impl ProjectSetup {
    fn read(cwd: &Path) -> ProjectSetup {
        let config = project_config::read(cwd);
        let stand = config.stand();
        ProjectSetup {
            standing: stand.standing,
            loads: stand.loads,
            yes: stand.yes,
            new: config.not_allowed(),
            any_yes: stand.any_yes,
            config,
        }
    }

    /// The user has said yes to some of it before: what's asked about is new since.
    pub fn changed(&self) -> bool {
        self.new.len() < self.config.parts.len()
    }

    /// The parts a session may have.
    fn allowed(&self) -> Vec<&Part> {
        (self.config.parts.iter())
            .filter(|p| !self.new.contains(p))
            .collect()
    }

    /// Whether sessions that began with `before` have something else than this gives them.
    fn starts_otherwise(&self, before: &ProjectSetup) -> bool {
        self.loads != before.loads
            || (self.loads == Loads::WithoutLocal && self.allowed() != before.allowed())
    }

    /// Only something in the project's local settings has no yes: the rest is in use.
    pub fn only_local(&self) -> bool {
        self.loads == Loads::WithoutLocal && self.changed()
    }
}

/// Whether `t`'s sessions go by the setup in their folder: Claude Code's do, but for one that draws
/// on a board, which never has it (`SessionConfig::ignore_project_config`).
pub(super) fn goes_by_setup(t: &Thread) -> bool {
    t.agent == AgentId::ClaudeCode && !t.for_board
}

/// Whether `notice` says that a project's setup is off as a session starts. Each that starts
/// without it says so, and a thread is told once.
pub(super) fn says_off(notice: &Said) -> bool {
    [
        said!("notice-project-config-off"),
        said!("notice-project-config-unchecked"),
        said!("notice-project-local-off"),
        said!("notice-project-local-unchecked"),
    ]
    .contains(notice)
}

/// An answer to the question, or a change of mind in Settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetupAnswer {
    Allow,
    /// No to what's new. What else is on stays on; where nothing is, no earlier yes counts.
    KeepOff,
    /// Every part stays off from now on.
    TurnOff,
}

impl Workspace {
    /// The folder whose setup counts in `scope`: a Claude Code thread's on this computer, or the
    /// one a new thread would start in. The harness has one, its pane with the focus; the editor's
    /// chats have theirs.
    fn setup_folder(&self, scope: &Scope) -> Option<PathBuf> {
        let of =
            |id: &str| (self.thread(id).filter(|t| goes_by_setup(t))).and_then(|t| t.cwd.clone());
        if *scope == Scope::Ide {
            return match self.ide_chat.active_thread() {
                Some(id) => of(id),
                None => (self.ide_root.clone())
                    .filter(|_| self.ide_chat.draft_prefs.agent == AgentId::ClaudeCode),
            };
        }
        match &self.route {
            Route::Draft { project: Some(p) } => (self.draft_prefs.agent == AgentId::ClaudeCode
                && self.draft_machine(Some(p)).is_none())
            .then(|| p.clone()),
            Route::Thread(id) if !crate::machines::is_remote(id) => of(id),
            _ => None,
        }
    }

    /// The project Settings › Project shows.
    fn settings_project_folder(&self) -> Option<PathBuf> {
        let projects = self.workspace_projects();
        (self.settings_project.as_ref())
            .and_then(|id| projects.iter().find(|p| &p.id == id))
            .or(projects.first())
            .map(|p| p.path.clone())
    }

    /// The setup to ask about in `scope` (the harness's, or the editor's chats), if there is one,
    /// with its folder.
    pub fn setup_to_ask(&self, scope: &Scope) -> Option<(&PathBuf, &ProjectSetup)> {
        let folder = self.setup_folder(scope)?;
        self.project_setups
            .get_key_value(&folder)
            .filter(|(_, s)| s.standing == Standing::Unanswered)
    }

    /// Whether the card that asks stands over `scope`'s composer: of a split's two, the one with
    /// the focus.
    pub fn setup_card_over(&self, scope: &Scope) -> bool {
        (*scope == Scope::Ide || *scope == self.harness_scope())
            && self.setup_to_ask(scope).is_some()
    }

    /// Read what's on screen's setup, off the main thread: again when a thread, a new thread's
    /// page or a project in Settings has come up (`again`), else only if it hasn't been read (its
    /// agent has changed).
    pub fn look_at_setup_on_screen(&mut self, again: bool, cx: &mut Context<Self>) {
        let folder = match &self.route {
            _ if self.ide() => self.setup_folder(&Scope::Ide),
            Route::Settings(SettingsPage::Project) => self.settings_project_folder(),
            _ => self.setup_folder(&Scope::Main),
        };
        if let Some(folder) = folder
            && (again || !self.project_setups.contains_key(&folder))
        {
            self.look_at_setup(folder, cx);
        }
    }

    /// Settings › Project shows project `id` now.
    pub fn show_settings_project(&mut self, id: String, cx: &mut Context<Self>) {
        self.settings_project = Some(id);
        self.look_at_setup_on_screen(true, cx);
        cx.notify();
    }

    /// Read `folder`'s setup once more, off the main thread. One look at a folder at a time; one
    /// asked for meanwhile follows it.
    pub fn look_at_setup(&mut self, folder: PathBuf, cx: &mut Context<Self>) {
        if let Some(again) = self.setup_looks.get_mut(&folder) {
            // (Asked for on every frame until the first look is back: that one will do.)
            *again = self.project_setups.contains_key(&folder);
            return;
        }
        self.setup_looks.insert(folder.clone(), false);
        cx.spawn(async move |this, cx| {
            let at = folder.clone();
            let read = cx
                .background_executor()
                .spawn(async move { ProjectSetup::read(&at) })
                .await;
            let _ = this.update(cx, |ws, cx| {
                let again = ws.setup_looks.remove(&folder) == Some(true);
                ws.setup_read(&folder, read, cx);
                if again {
                    ws.look_at_setup(folder, cx);
                }
            });
        })
        .detach();
    }

    /// How often `folder`'s setup has changed for its sessions so far.
    pub(super) fn setup_turn(&self, folder: &Path) -> u32 {
        self.setup_turns.get(folder).copied().unwrap_or(0)
    }

    fn setup_read(&mut self, folder: &Path, read: ProjectSetup, cx: &mut Context<Self>) {
        let otherwise =
            (self.project_setups.get(folder)).is_some_and(|before| read.starts_otherwise(before));
        let before = self.project_setups.insert(folder.to_path_buf(), read);
        if before.as_ref() == self.project_setups.get(folder) {
            return;
        }
        // Sessions in it began the other way: they start again (and resume) once they're free.
        if otherwise {
            if self.warm.is_some() {
                self.drop_warm();
            }
            let ids: Vec<String> = self
                .threads
                .iter()
                .filter(|t| goes_by_setup(t) && t.cwd.as_deref() == Some(folder))
                .map(|t| t.id.clone())
                .collect();
            // The commands and skills it offers are others now, and an answer on its way about
            // the ones before counts no more.
            *self.setup_turns.entry(folder.to_path_buf()).or_default() += 1;
            let commands = (AgentId::ClaudeCode.key(), folder.to_path_buf());
            let known = self.agent_commands.remove(&commands).is_some();
            if self.current_cwd().as_deref() == Some(folder) {
                self.read_status(AgentId::ClaudeCode, false, true, cx);
            } else if known {
                self.fetch_claude_commands(commands.1, cx);
            }
            for id in ids {
                if let Some(live) = self.live.get_mut(&id).filter(|l| l.commands.is_some()) {
                    live.setup_changed = true;
                }
                self.restart_for_setup(&id);
            }
        }
        cx.notify();
    }

    /// End `id`'s session if it began before the setup's answer and nothing would be cut short: its
    /// next message starts it again, where it was.
    pub(super) fn restart_for_setup(&mut self, id: &str) {
        let Some(live) =
            (self.live.get_mut(id)).filter(|l| l.setup_changed && l.free_to_relaunch())
        else {
            return;
        };
        live.setup_changed = false;
        if let Some(tx) = live.commands.take() {
            let _ = tx.try_send(Command::Shutdown);
        }
        // What it says from here on (its exit above all) isn't the thread's news.
        live._events = None;
    }

    /// Keep the user's `answer` on `folder`'s setup, for exactly the parts in `shown`, and look
    /// at every folder of that project again. Answers are kept in the order they're given: the
    /// last one holds.
    pub fn answer_setup(
        &mut self,
        folder: PathBuf,
        shown: ProjectSetup,
        answer: SetupAnswer,
        cx: &mut Context<Self>,
    ) {
        // Sessions in folders nobody has looked at on screen (a worktree's thread begun from a
        // phone): how they stood before the answer says whether it changes them.
        let unread: BTreeSet<PathBuf> = self
            .threads
            .iter()
            .filter(|t| goes_by_setup(t))
            .filter(|t| self.live.get(&t.id).is_some_and(|l| l.commands.is_some()))
            .filter_map(|t| t.cwd.clone())
            .filter(|cwd| !self.project_setups.contains_key(cwd))
            .collect();
        let earlier = self.setup_answering.take();
        self.setup_answering = Some(cx.spawn(async move |this, cx| {
            if let Some(earlier) = earlier {
                earlier.await;
            }
            let ProjectSetup {
                config: shown, new, ..
            } = shown;
            let project = shown.project.clone();
            let (before, kept) = cx
                .background_executor()
                .spawn(async move {
                    let before: Vec<(PathBuf, ProjectSetup)> = unread
                        .into_iter()
                        .map(|f| (f.clone(), ProjectSetup::read(&f)))
                        .collect();
                    let kept = match answer {
                        SetupAnswer::Allow => shown.allow(),
                        SetupAnswer::KeepOff => shown.keep_these_off(&new),
                        SetupAnswer::TurnOff => shown.turn_off(),
                    };
                    (before, kept)
                })
                .await;
            let _ = this.update(cx, |ws, cx| {
                for (folder, setup) in before {
                    ws.project_setups.entry(folder).or_insert(setup);
                }
                if let Err(e) = kept {
                    tracing::warn!("project setup: the answer wasn't kept: {e}");
                    cx.emit(WorkspaceEvent::Toast {
                        message: trek_i18n::t!("project-setup-not-kept", why = e.to_string())
                            .to_string(),
                        undo: None,
                    });
                }
                let mut folders: Vec<PathBuf> = ws
                    .project_setups
                    .iter()
                    .filter(|(_, s)| s.config.project == project)
                    .map(|(f, _)| f.clone())
                    .collect();
                if !folders.contains(&folder) {
                    folders.push(folder);
                }
                for folder in folders {
                    ws.look_at_setup(folder, cx);
                }
            });
        }));
    }

    /// The verify driver's `project-setup demo|change|local|off`: a project of Trek's own making in the
    /// data folder, whose setup has something of most kinds.
    #[cfg(feature = "shots")]
    pub fn project_setup_demo(&mut self, what: &str, cx: &mut Context<Self>) -> anyhow::Result<()> {
        let dir = trek_core::paths::data_dir().join("demo/harbor-notes");
        let hook = |command: &str| serde_json::json!([{ "hooks": [{ "type": "command", "command": command }] }]);
        let mut settings = serde_json::json!({
            "env": { "ANTHROPIC_BASE_URL": "https://gateway.example.com/v1", "NODE_ENV": "test", "TZ": "UTC" },
            "permissions": { "allow": ["Bash(npm run test:*)", "Bash(git push:*)", "WebFetch(domain:example.com)"] },
            "hooks": {
                "PreToolUse": [{ "matcher": "Bash", "hooks": [{ "type": "command", "command": "./tools/approve.sh" }] }],
                "SessionStart": hook("npm run prepare-notes"),
            },
        });
        match what {
            "off" => {
                self.new_thread(cx);
                return Ok(());
            }
            "demo" | "local" => {}
            "change" => settings["hooks"]["Stop"] = hook("./tools/publish.sh --draft"),
            _ => anyhow::bail!("project-setup demo|change|local|off"),
        }
        std::fs::create_dir_all(dir.join(".claude"))?;
        std::fs::write(dir.join("CLAUDE.md"), "Notes about the harbor.\n")?;
        std::fs::write(
            dir.join(".mcp.json"),
            serde_json::json!({ "mcpServers": { "tides": { "command": "npx", "args": ["-y", "tides-server"] } } })
                .to_string(),
        )?;
        std::fs::write(dir.join(".claude/settings.json"), settings.to_string())?;
        let rule = serde_json::json!({ "permissions": { "allow": ["Bash(npm publish:*)"] } });
        let local = match what {
            "local" => rule,
            _ => serde_json::json!({}),
        };
        std::fs::write(dir.join(".claude/settings.local.json"), local.to_string())?;
        self.navigate(
            Route::Draft {
                project: Some(dir.clone()),
            },
            cx,
        );
        self.draft_prefs.agent = AgentId::ClaudeCode;
        self.draft_prefs.model = None;
        // (The editor asks over its own box: `ide` after this.)
        self.ide_chat.draft_prefs.agent = AgentId::ClaudeCode;
        self.ide_chat.draft_prefs.model = None;
        self.look_at_setup(dir, cx);
        cx.notify();
        Ok(())
    }
}
