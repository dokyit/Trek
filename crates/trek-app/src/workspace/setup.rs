//! The workspace's side of setup that waits (`crate::setup`): asking for a feature's permissions
//! in context, installing and signing in to an agent from the new-thread screen without a
//! terminal, and the setup checklist's state.

use super::{Route, Scope, SettingsPage, Workspace, WorkspaceEvent};
use crate::onboarding::Step;
use crate::permissions::{self, Grant, Permission, Status};
use crate::setup::{Connect, Feature, Stage};
use gpui_kit::Context;
use std::time::Duration;
use trek_agents::opencode_free::{self, FreeModel};
use trek_core::AgentId;
use trek_core::detect::{Availability, DetectedAgent};
use trek_i18n::{Said, said, t};

/// How long an install or a sign-in may take before Trek stops waiting for it.
const CONNECT_LIMIT: Duration = Duration::from_secs(15 * 60);

/// What a command run for the connect panel said: a line, or that it ended (and how).
enum Out {
    Line(Said),
    Done(Result<(), Said>),
}

/// How OpenRouter's sign-in is going, from its task to the panel. No `Debug`: one carries the
/// key, which is never printed.
enum Free {
    /// OpenRouter's page, to open in the browser.
    Page(String),
    Line(Said),
    Failed(Said),
    Key {
        key: String,
        model: String,
    },
}

/// What an agent's install prints, as the isolated app plays it.
const REHEARSED_INSTALL: &[&str] = &["Downloading the installer…", "Installed to ~/.local/bin"];

/// Its sign-in, as the isolated app plays it.
const REHEARSED_SIGN_IN: &[&str] = &["Opening the sign-in page in your browser…", "Signed in."];

/// OpenRouter's, as the isolated app plays it.
const REHEARSED_OPENROUTER: &[&str] = &[
    "Opening the sign-in page in your browser…",
    "Choosing a free model…",
];

/// "Start free" asking OpenCode what's free, as the isolated app plays it.
const REHEARSED_FREE: &[&str] = &["Asking OpenCode which models are free…"];

/// The isolated app and the tests never run a real installer or sign in to anything: they walk
/// the stages, and the mock is the agent that's ready at the end.
fn rehearsing() -> bool {
    cfg!(any(test, feature = "test-support")) || (trek_core::paths::isolated() && !real_setup())
}

/// An isolated run that sets an agent up for real (`TREK_REAL_SETUP=1` with `--real-agents`), to
/// see an install through on a clean computer. Only with a home of its own inside the run's data
/// folder: an installer writes to the home folder, and the user's stays out of reach.
fn real_setup() -> bool {
    cfg!(feature = "shots")
        && trek_core::paths::real_agents()
        && std::env::var_os("TREK_REAL_SETUP").is_some_and(|v| v == "1")
        && trek_core::paths::home().starts_with(trek_core::paths::data_dir())
}

/// What OpenCode last said it offers for nothing, for the models offered in place of one that
/// didn't answer.
#[derive(Debug, Clone, Default, PartialEq)]
pub enum FreeList {
    /// Not asked since launch, or it couldn't say.
    #[default]
    Unknown,
    Asking,
    Listed(Vec<FreeModel>),
}

/// `thread` runs on one of OpenCode's free models, on this computer.
pub(crate) fn on_free_model(thread: &trek_core::store::Thread) -> bool {
    thread.agent == crate::setup::free_agent()
        && !crate::machines::is_remote(&thread.id)
        && (thread.model.as_deref()).is_some_and(opencode_free::picked_free)
}

/// `thread` runs on OpenCode, on this computer, and nobody has named its model.
pub(crate) fn on_no_model(thread: &trek_core::store::Thread) -> bool {
    thread.agent == crate::setup::free_agent()
        && !crate::machines::is_remote(&thread.id)
        && thread.model.is_none()
}

impl Workspace {
    /// Ask for `feature`'s permissions on the card over the composer, if any isn't granted.
    /// `on_its_own`: the feature was just used (not a button for it): each asks that way once.
    pub fn ask_for(&mut self, feature: Feature, on_its_own: bool, cx: &mut Context<Self>) {
        if crate::setup::missing(&feature, permissions::status).is_empty() {
            return;
        }
        if on_its_own {
            if !self.settings.onboarding.ask_once(feature.key()) {
                return;
            }
            self.save_settings(cx);
        }
        self.permission_ask = Some(feature);
        self.watch_permission_ask(cx);
        cx.notify();
    }

    /// The ask card's "Not now".
    pub fn dismiss_permission_ask(&mut self, cx: &mut Context<Self>) {
        self.permission_ask = None;
        self.permission_poll = None;
        cx.notify();
    }

    /// One of the ask card's buttons: macOS's own prompt where there is one (once), else the pane
    /// in System Settings; a Trek replaced on disk restarts.
    pub fn grant_for_ask(&mut self, p: Permission, cx: &mut Context<Self>) {
        let status = permissions::status(p);
        if status == Status::Replaced {
            self.restart_trek(cx);
            return;
        }
        match p.grant(status, self.permission_prompted.contains(&p)) {
            Grant::Prompt => {
                self.permission_prompted.insert(p);
                permissions::prompt(p);
            }
            Grant::Pane => permissions::open_pane(p, cx),
        }
        cx.notify();
    }

    /// While the ask card is up, look at its permissions every second: it goes once they're all
    /// granted, and its buttons follow what was answered.
    fn watch_permission_ask(&mut self, cx: &mut Context<Self>) {
        self.permission_poll = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let Ok(open) = this.update(cx, |ws, cx| {
                    let Some(feature) = ws.permission_ask.clone() else {
                        return false;
                    };
                    if crate::setup::missing(&feature, permissions::status).is_empty() {
                        ws.permission_ask = None;
                    }
                    cx.notify();
                    ws.permission_ask.is_some()
                }) else {
                    break;
                };
                if !open {
                    break;
                }
            }
        }));
    }

    /// A finished tool call said macOS refused it a protected folder: offer Full Disk Access
    /// (macOS only; once on its own).
    pub(super) fn check_protected_refusal(&mut self, output: &str, cx: &mut Context<Self>) {
        if !cfg!(target_os = "macos") && !cfg!(any(test, feature = "test-support")) {
            return;
        }
        if let Some(folder) = crate::setup::protected_refusal(output, &trek_core::paths::home()) {
            self.ask_for(Feature::ProtectedFolder(folder), true, cx);
        }
    }

    /// Setup step `key` was opened: the card under a new thread doesn't suggest it again.
    pub fn looked_at_setup_step(&mut self, key: &str, cx: &mut Context<Self>) {
        let new = self.settings.onboarding.look_at(key);
        self.note_setup(new, cx);
    }

    /// Setup step `key` was settled, with Done or Continue: the checklist ticks it off, whether
    /// something was changed on it or the user keeps it as it was.
    pub fn keep_setup_step(&mut self, key: &str, cx: &mut Context<Self>) {
        let new = self.settings.onboarding.keep(key);
        self.note_setup(new, cx);
    }

    /// Only written down: nothing else follows from a tick (`save_settings` would sync the phone
    /// server and the defaults as well).
    fn note_setup(&mut self, new: bool, cx: &mut Context<Self>) {
        if new && let Err(e) = self.settings.save() {
            self.save_failed(&e, cx);
        }
    }

    /// Whether setup is over, looked at on every move to another screen: everything on its list
    /// is done. A look or an access level chosen in Settings is settled from then on, even if the
    /// user goes back to the one Trek starts with.
    pub(super) fn follow_setup(&mut self, cx: &mut Context<Self>) {
        let setup = &self.settings.onboarding;
        if !setup.completed || setup.setup_over {
            return;
        }
        for item in crate::setup::checklist_here(self) {
            if item.done && matches!(item.step, Step::Appearance | Step::Approvals) {
                self.keep_setup_step(item.step.key(), cx);
            }
        }
        if !self.setup_left() {
            self.finish_setup(cx);
        }
    }

    /// Setup has something left on its list and the user hasn't put it away: Settings lists Get
    /// Set Up, and a new thread has its card.
    pub fn setup_left(&self) -> bool {
        let s = &self.settings.onboarding;
        s.completed && !s.setup_over && crate::setup::checklist_here(self).iter().any(|i| !i.done)
    }

    /// Setup is over: its page and its card go, and stay gone even if a step that was done comes
    /// undone (no agent ready has a card of its own). Settings › General opens it again.
    pub fn finish_setup(&mut self, cx: &mut Context<Self>) {
        if self.settings.onboarding.setup_over {
            return;
        }
        self.settings.onboarding.setup_over = true;
        self.save_settings(cx);
        cx.notify();
    }

    /// The user put setup away with things left on it: say where it went, and leave its page.
    pub fn hide_setup(&mut self, cx: &mut Context<Self>) {
        self.finish_setup(cx);
        if self.route == Route::Settings(SettingsPage::GetSetUp) {
            self.navigate(Route::Settings(SettingsPage::General), cx);
        }
        cx.emit(WorkspaceEvent::Toast {
            message: t!("setup-hidden"),
            undo: None,
        });
    }

    /// Open setup step `step` alone, from the checklist or the card under a new thread; done, it
    /// comes back to where it was opened.
    pub fn open_setup_step(&mut self, step: Step, cx: &mut Context<Self>) {
        let from = match &self.route {
            Route::Onboarding => Route::Settings(SettingsPage::GetSetUp),
            route => route.clone(),
        };
        self.open_onboarding(Some(step), cx);
        self.onboarding_return = Some(from);
    }

    /// No agent can answer yet: nothing signed in here, not even an API key or a local model.
    pub fn needs_an_agent(&self) -> bool {
        #[cfg(feature = "shots")]
        if self.no_agent_demo {
            return true;
        }
        self.ready_agents_found().is_empty()
    }

    /// What's found here, for the new-thread screen's ways to start.
    pub fn agents_to_start_with(&self) -> Vec<DetectedAgent> {
        // The capture build's `setup-demo` is a computer with nobody signed in, whatever is here,
        // but for the agents it makes up itself (they have no path).
        #[cfg(feature = "shots")]
        if self.no_agent_demo {
            let shown =
                |a: &&DetectedAgent| a.availability != Availability::Ready || a.path.is_none();
            return self.agents.iter().filter(shown).cloned().collect();
        }
        self.agents.clone()
    }

    /// The main window is on a new thread that starts on this computer, with this computer's
    /// agents (not on another machine, with its).
    pub(crate) fn draft_starts_here(&self) -> bool {
        matches!(&self.route, Route::Draft { project }
            if self.draft_machine(project.as_deref()).is_none())
    }

    /// The first look for agents since launch isn't over: what's here isn't known yet. (A later
    /// one leaves what's known as it is until it ends.)
    pub fn first_look(&self) -> bool {
        self.detecting && !self.looked && self.connect.is_none()
    }

    /// `scope`'s message box is the new-thread screen's and no agent is ready to answer it: the
    /// panel over it (`setup::connect_panel`) sets one up. What's typed waits there. During the
    /// first look, only on a first run: any other Trek has an agent, and may be written to at once.
    pub fn no_agent_yet(&self, scope: &Scope) -> bool {
        *scope == Scope::Main
            && self.draft_starts_here()
            && self.needs_an_agent()
            && (self.pick_default_agent || !self.first_look())
    }

    /// Puts away a setup that waits for the user (its sign-in to be pressed, or a failure) once an
    /// agent is ready another way: signed in from Settings or a terminal, or a key added.
    pub(super) fn forget_setup_not_needed(&mut self, cx: &mut Context<Self>) {
        cx.observe_self(|ws, _| {
            let waits = (ws.connect.as_ref()).is_some_and(|c| {
                matches!(
                    c.stage,
                    Stage::ToSignIn | Stage::Choose(_) | Stage::Failed(_)
                )
            });
            if (waits || ws.free_unfinished && ws.connect.is_none()) && !ws.needs_an_agent() {
                ws.end_free_start(None);
                ws.connect = None;
            }
        })
        .detach();
    }

    /// An install or sign-in from the new-thread screen is under way (or its sign-in waits to be
    /// started).
    pub(crate) fn connecting(&self) -> bool {
        self.connect
            .as_ref()
            .is_some_and(|c| !matches!(c.stage, Stage::Failed(_)))
    }

    /// Install (where it isn't) and sign in to `agent`, the new-thread screen's choice, without
    /// a terminal: the panel shows how it's going, and the agent is picked once it's ready.
    pub fn connect_agent(&mut self, agent: AgentId, cx: &mut Context<Self>) {
        if self.connecting() {
            return;
        }
        // Its steps are read from the top.
        self.connect_scroll.set_offset(Default::default());
        if agent == crate::setup::free_agent() {
            self.start_free(cx);
            return;
        }
        if agent == crate::setup::openrouter_agent() {
            self.start_openrouter(cx);
            return;
        }
        crate::privacy::count_setup_step_of("start", &agent);
        // Turned off in Settings: choosing it here turns it on again.
        if self.settings.disabled_agents.contains(&agent.key()) {
            self.settings.disabled_agents.retain(|k| *k != agent.key());
            self.save_settings(cx);
            if self.ready_agents_found().contains(&agent) {
                self.connect = Some(Connect {
                    agent,
                    stage: Stage::SigningIn,
                    installed: true,
                    line: Said::default(),
                    url: None,
                });
                // The isolated app's agent is made up: nothing may run on it.
                self.connected(rehearsing(), cx);
                return;
            }
        }
        let Some(setup) = trek_core::catalog::agent_setup(&agent.key()) else {
            return;
        };
        let installed = self
            .agents
            .iter()
            .any(|a| a.agent == agent && a.availability != Availability::NotInstalled);
        self.connect = Some(Connect {
            agent: agent.clone(),
            stage: if installed {
                Stage::SigningIn
            } else {
                Stage::Installing
            },
            installed,
            line: Said::default(),
            url: None,
        });
        cx.notify();
        if installed {
            self.sign_in_to_connect(agent, cx);
            return;
        }
        if rehearsing() {
            let then = |ws: &mut Self, cx: &mut Context<Self>| ws.connect_installed(cx);
            self.connect_task = Some(self.rehearse_connect(REHEARSED_INSTALL, then, cx));
            return;
        }
        let install = setup.install.to_string();
        self.connect_task = Some(cx.spawn(async move |this, cx| {
            if let Err(why) = run_for_panel(&this, shell(&install), cx).await {
                let _ = this.update(cx, |ws, cx| {
                    ws.connect_failed(said!("setup-install-stopped", why = why), cx)
                });
                return;
            }
            let _ = this.update(cx, |ws, _| {
                if let Some(c) = &ws.connect {
                    crate::privacy::count_setup_step_of("installed", &c.agent);
                }
            });
            let found = look_again(&this, &agent, cx).await;
            let _ = this.update(cx, |ws, cx| match found {
                Some(Availability::Ready) => ws.connected(false, cx),
                Some(Availability::NeedsLogin) => ws.connect_installed(cx),
                _ => ws.connect_failed(said!("setup-installed-not-found"), cx),
            });
        }));
    }

    /// The agent the panel is setting up is on this computer now. Its sign-in opens the browser,
    /// so it waits for the user to press for it: an install can take a while, and they may be
    /// doing something else.
    fn connect_installed(&mut self, cx: &mut Context<Self>) {
        let Some(c) = self.connect.as_mut() else {
            return;
        };
        c.installed = true;
        c.stage = Stage::ToSignIn;
        c.line = Said::default();
        c.url = None;
        // Elsewhere in Trek, the panel isn't there to say so.
        if !matches!(self.route, Route::Draft { .. }) {
            let message = t!("agent-installed-sign-in", name = c.agent.display_name());
            cx.emit(WorkspaceEvent::Toast {
                message,
                undo: None,
            });
        }
        cx.notify();
    }

    /// The panel's "Sign in to Claude", once the agent is installed.
    pub fn connect_sign_in(&mut self, cx: &mut Context<Self>) {
        let Some(c) = self.connect.as_mut() else {
            return;
        };
        if c.stage != Stage::ToSignIn {
            return;
        }
        c.stage = Stage::SigningIn;
        let agent = c.agent.clone();
        cx.notify();
        self.sign_in_to_connect(agent, cx);
    }

    /// Run `agent`'s own sign-in for the panel, which is at `SigningIn`.
    fn sign_in_to_connect(&mut self, agent: AgentId, cx: &mut Context<Self>) {
        if rehearsing() {
            let then = |ws: &mut Self, cx: &mut Context<Self>| ws.connected(true, cx);
            self.connect_task = Some(self.rehearse_connect(REHEARSED_SIGN_IN, then, cx));
            return;
        }
        let Some(setup) = trek_core::catalog::agent_setup(&agent.key()) else {
            return;
        };
        let login = setup.login.to_string();
        // The CLI by the path the scan found it at: a fresh install may not be on PATH yet.
        let program = self
            .agents
            .iter()
            .find(|a| a.agent == agent)
            .and_then(|a| a.path.clone());
        self.connect_task = Some(cx.spawn(async move |this, cx| {
            let command = with_program(&login, program.as_deref());
            let signed = run_for_panel(&this, command, cx).await;
            let found = look_again(&this, &agent, cx).await;
            let _ = this.update(cx, |ws, cx| {
                if found == Some(Availability::Ready) {
                    return ws.connected(false, cx);
                }
                let name = agent.display_name();
                let why = match signed {
                    Err(why) => said!("setup-sign-in-stopped", name = name, why = why),
                    Ok(()) => said!("setup-still-signed-out", name = name),
                };
                ws.connect_failed(why, cx)
            });
        }));
    }

    /// "Start free": OpenCode, installed when it isn't here, on one of the models it offers for
    /// nothing (`trek_agents::opencode_free`). No account and no sign-in, and an OpenCode that's
    /// here already is used as it is: which model a thread runs on is Trek's setting, never
    /// OpenCode's.
    pub fn start_free(&mut self, cx: &mut Context<Self>) {
        if self.connecting() {
            return;
        }
        let agent = crate::setup::free_agent();
        crate::privacy::count_setup_step_of("start", &agent);
        self.free_unfinished = true;
        let installed = self
            .agents
            .iter()
            .any(|a| a.agent == agent && a.availability != Availability::NotInstalled);
        self.connect = Some(Connect {
            agent: agent.clone(),
            stage: match installed {
                true => Stage::Choosing,
                false => Stage::Installing,
            },
            installed,
            line: Said::default(),
            url: None,
        });
        cx.notify();
        if installed {
            self.choose_free(cx);
            return;
        }
        if rehearsing() {
            let then = |ws: &mut Self, cx: &mut Context<Self>| ws.free_installed(cx);
            self.connect_task = Some(self.rehearse_connect(REHEARSED_INSTALL, then, cx));
            return;
        }
        let Some(setup) = trek_core::catalog::agent_setup(&agent.key()) else {
            return;
        };
        let install = setup.install.to_string();
        self.connect_task = Some(cx.spawn(async move |this, cx| {
            if let Err(why) = install_for_panel(&this, &install, cx).await {
                let _ = this.update(cx, |ws, cx| {
                    ws.connect_failed(said!("setup-install-stopped", why = why), cx)
                });
                return;
            }
            let found = look_again(&this, &agent, cx).await;
            let _ = this.update(cx, |ws, cx| match found {
                Some(Availability::Ready | Availability::NeedsLogin) => ws.free_installed(cx),
                _ => ws.connect_failed(said!("setup-installed-not-found"), cx),
            });
        }));
    }

    /// OpenCode is on this computer now: a model is chosen next.
    fn free_installed(&mut self, cx: &mut Context<Self>) {
        let Some(c) = self.connect.as_mut() else {
            return;
        };
        crate::privacy::count_setup_step_of("installed", &c.agent);
        c.installed = true;
        c.stage = Stage::Choosing;
        c.line = Said::default();
        self.choose_free(cx);
    }

    /// Ask OpenCode what's free and start on the best of those Trek has checked. When none of them is
    /// there, the person chooses among what there is, and when there's nothing, that's said: a paid
    /// model never stands in, nor a free one nobody has read the terms of.
    fn choose_free(&mut self, cx: &mut Context<Self>) {
        cx.notify();
        self.look_at_opencode(cx);
        if rehearsing() {
            let then = |ws: &mut Self, cx: &mut Context<Self>| ws.connected(true, cx);
            self.connect_task = Some(self.rehearse_connect(REHEARSED_FREE, then, cx));
            return;
        }
        let listed = self.ask_whats_free();
        self.connect_task = Some(cx.spawn(async move |this, cx| {
            let mut listed = listed
                .recv()
                .await
                .unwrap_or_else(|_| Err(said!("setup-asking-stopped")));
            if listed.as_ref().is_ok_and(|free| !free.is_empty())
                && let Err(why) = opencode_answers(&this, cx).await
            {
                listed = Err(why);
            }
            let _ = this.update(cx, |ws, cx| match listed {
                Ok(free) => ws.free_listed(free, cx),
                Err(why) => ws.connect_failed(why, cx),
            });
        }));
    }

    /// An OpenCode that was turned off in Settings is on again, as starting free chooses it: for
    /// good once that's done (`end_free_start`). One that didn't answer Trek last time is asked
    /// again.
    fn look_at_opencode(&mut self, cx: &mut Context<Self>) {
        let key = crate::setup::free_agent().key();
        let was_off = self.settings.disabled_agents.contains(&key);
        if was_off {
            self.settings.disabled_agents.retain(|k| *k != key);
            self.free_was_off = true;
        }
        let failed =
            (self.acp_info.get(&key)).is_some_and(|i| i.as_ref().map_or(true, |i| i.needs_auth));
        if failed {
            self.acp_info.remove(&key);
        }
        if was_off || failed {
            self.reprobe_acp_agent(&key, cx);
        }
    }

    /// "Start free" ended, with `chosen` as the agent to start with if it got there or another way
    /// did. Without one, an OpenCode it turned on is off again; one it installed stays, and still
    /// isn't an agent to start with: it would run on a model nobody has picked.
    fn end_free_start(&mut self, chosen: Option<&AgentId>) {
        let free = crate::setup::free_agent();
        let off = std::mem::take(&mut self.free_was_off) && chosen != Some(&free);
        if off {
            self.settings.disabled_agents.push(free.key());
        }
        // Another agent is ready, or OpenCode is the person's to turn on: it's one more to pick
        // then, as anywhere it's installed.
        if off || chosen.is_some() || !self.needs_an_agent() {
            self.free_unfinished = false;
        }
    }

    /// Ask the OpenCode on this computer what it offers for nothing.
    fn ask_whats_free(&self) -> async_channel::Receiver<Result<Vec<FreeModel>, Said>> {
        // By the path the scan found it at: a fresh install may not be on PATH yet.
        let bin = self
            .agents
            .iter()
            .find(|a| a.agent == crate::setup::free_agent())
            .and_then(|a| a.path.clone());
        let (tx, rx) = async_channel::bounded(1);
        trek_core::runtime().spawn(async move {
            let listed = match bin.or_else(trek_core::detect::opencode) {
                Some(bin) => opencode_free::free_models(&bin).await,
                None => Err(said!("setup-no-opencode")),
            };
            let _ = tx.send(listed).await;
        });
        rx
    }

    /// A turn on one of OpenCode's free models failed: read again what's free now, for the models
    /// offered in its place (`free_help`).
    pub(super) fn look_for_free_models(&mut self, thread: &str, cx: &mut Context<Self>) {
        if self
            .thread(thread)
            .is_some_and(|t| on_free_model(t) || on_no_model(t))
        {
            self.list_free_models(cx);
        }
    }

    /// Read what OpenCode offers for nothing now into `free_models`. What it said before stays
    /// there until it answers.
    pub fn list_free_models(&mut self, cx: &mut Context<Self>) {
        if rehearsing() || self.free_models == FreeList::Asking {
            return;
        }
        if self.free_models == FreeList::Unknown {
            self.free_models = FreeList::Asking;
        }
        let listed = self.ask_whats_free();
        let task = cx.spawn(async move |this, cx| {
            let said = listed.recv().await;
            let _ = this.update(cx, |ws, cx| {
                match said {
                    Ok(Ok(free)) => ws.free_models = FreeList::Listed(free),
                    _ if ws.free_models == FreeList::Asking => ws.free_models = FreeList::Unknown,
                    _ => {}
                }
                cx.notify();
            });
        });
        self.keep(task);
    }

    /// OpenCode said what's free, for the panel.
    pub fn free_listed(&mut self, free: Vec<FreeModel>, cx: &mut Context<Self>) {
        self.free_models = FreeList::Listed(free.clone());
        if !self.starting_free() {
            return;
        }
        // It answered, so it's on this computer: only the choice of a model is left to do.
        if let Some(c) = self.connect.as_mut() {
            c.installed = true;
        }
        if let Some(model) = opencode_free::pick(&free) {
            self.started_free(crate::setup::free_agent(), model.id.clone(), cx);
        } else if free.is_empty() {
            self.connect_failed(said!("setup-nothing-free"), cx);
        } else if let Some(c) = self.connect.as_mut() {
            c.stage = Stage::Choose(free);
            cx.notify();
        }
    }

    /// The panel's choice among the free models there are.
    pub fn choose_free_model(&mut self, model: &str, cx: &mut Context<Self>) {
        let offered = matches!(
            self.connect.as_ref().map(|c| &c.stage),
            Some(Stage::Choose(free)) if free.iter().any(|m| m.id == model)
        );
        if offered {
            self.chose_model(&crate::setup::free_agent(), model, cx);
            self.started_free(crate::setup::free_agent(), model.to_string(), cx);
        }
    }

    /// OpenRouter's free models: a key from OpenRouter's own sign-in in the browser
    /// (`trek_agents::free_start`), kept as any API key is, and new threads on a free model.
    /// Nothing to copy, and nothing spent unless a paid model is picked later.
    pub fn start_openrouter(&mut self, cx: &mut Context<Self>) {
        if self.connecting() {
            return;
        }
        let agent = crate::setup::openrouter_agent();
        crate::privacy::count_setup_step_of("start", &agent);
        self.connect_scroll.set_offset(Default::default());
        self.connect = Some(Connect {
            agent,
            stage: Stage::SigningIn,
            // Trek's own agent answers: there's nothing to install.
            installed: true,
            line: Said::default(),
            url: None,
        });
        cx.notify();
        if rehearsing() {
            let then = |ws: &mut Self, cx: &mut Context<Self>| ws.connected(true, cx);
            self.connect_task = Some(self.rehearse_connect(REHEARSED_OPENROUTER, then, cx));
            return;
        }
        let (tx, rx) = async_channel::unbounded::<Free>();
        trek_core::runtime().spawn(async move {
            let work = async {
                let sign_in = trek_agents::free_start::begin().await?;
                let _ = tx.send(Free::Page(sign_in.url.clone())).await;
                let key = sign_in.finish().await?;
                let _ = tx.send(Free::Line(said!("setup-choosing-model"))).await;
                let model = trek_agents::free_start::free_model().await;
                Ok::<_, Said>((key, model))
            };
            // The panel's Cancel, or Trek closing: the port closes with the sign-in.
            let closed = async {
                while !tx.is_closed() {
                    tokio::time::sleep(Duration::from_millis(500)).await;
                }
            };
            let done = tokio::select! {
                done = work => done,
                _ = closed => return,
            };
            let _ = tx
                .send(match done {
                    Ok((key, model)) => Free::Key { key, model },
                    Err(why) => Free::Failed(why),
                })
                .await;
        });
        self.connect_task = Some(cx.spawn(async move |this, cx| {
            while let Ok(said) = rx.recv().await {
                match said {
                    Free::Page(url) => {
                        let _ = this.update(cx, |ws, cx| {
                            if let Some(c) = ws.connect.as_mut() {
                                c.url = Some(url.clone());
                            }
                            cx.open_url(&url);
                            cx.notify();
                        });
                    }
                    Free::Line(line) => {
                        let _ = this.update(cx, |ws, cx| {
                            if let Some(c) = ws.connect.as_mut() {
                                c.line = line;
                            }
                            cx.notify();
                        });
                    }
                    Free::Failed(why) => {
                        let _ = this.update(cx, |ws, cx| ws.connect_failed(why, cx));
                        return;
                    }
                    Free::Key { key, model } => {
                        // Kept on a task of its own: Cancel now can't stop it half way, with
                        // the key kept and its provider not listed.
                        let _ = this.update(cx, |ws, cx| {
                            let saved = ws.save_api_key(crate::setup::OPENROUTER, &key, cx);
                            cx.spawn(async move |this, cx| {
                                let _ = match saved.await {
                                    Ok(()) => this.update(cx, |ws, cx| {
                                        // After a Cancel that came as the key was being kept,
                                        // the key stays and nothing else changes.
                                        match ws.starting_openrouter() {
                                            true => ws.started_free(
                                                crate::setup::openrouter_agent(),
                                                model,
                                                cx,
                                            ),
                                            false => cx.notify(),
                                        }
                                    }),
                                    Err(e) => this.update(cx, |ws, cx| {
                                        // Not another agent's setup, started since a Cancel.
                                        if ws.starting_openrouter() {
                                            ws.connect_failed(
                                                said!("setup-key-not-kept", error = e.to_string()),
                                                cx,
                                            )
                                        }
                                    }),
                                };
                            })
                            .detach();
                        });
                        return;
                    }
                }
            }
        }));
    }

    /// The panel is setting up "Start free".
    fn starting_free(&self) -> bool {
        (self.connect.as_ref()).is_some_and(|c| c.agent == crate::setup::free_agent())
    }

    /// The panel is signing in to OpenRouter.
    fn starting_openrouter(&self) -> bool {
        (self.connect.as_ref()).is_some_and(|c| c.agent == crate::setup::openrouter_agent())
    }

    /// A free start is done: new threads start with `agent` on `model`, a free one, as does the
    /// one being written.
    fn started_free(&mut self, agent: AgentId, model: String, cx: &mut Context<Self>) {
        crate::privacy::count_setup_step_of("ready", &agent);
        self.end_free_start(Some(&agent));
        self.connect = None;
        self.connect_task = None;
        self.drop_warm();
        #[cfg(feature = "shots")]
        {
            self.no_agent_demo = false;
        }
        self.settings.disabled_agents.retain(|k| *k != agent.key());
        // The side chat and the editor's chat too: nothing could answer them before either.
        for p in [
            &mut self.draft_prefs,
            &mut self.ide_chat.draft_prefs,
            &mut self.side_chat.draft_prefs,
        ] {
            p.agent = agent.clone();
            p.model = Some(model.clone());
        }
        self.settings.general.default_agent = agent.key();
        self.settings.general.default_model = Some(model);
        self.settings.general.default_account = None;
        self.save_settings(cx);
        cx.emit(WorkspaceEvent::Toast {
            message: t!("setup-free-ready"),
            undo: None,
        });
        cx.emit(WorkspaceEvent::FocusComposer);
        cx.notify();
    }

    /// The connect panel's Cancel: the install or sign-in is stopped (its process ends with the
    /// task).
    pub fn cancel_connect(&mut self, cx: &mut Context<Self>) {
        // One that failed counted already.
        if let Some(c) = self
            .connect
            .as_ref()
            .filter(|c| !matches!(c.stage, Stage::Failed(_)))
        {
            crate::privacy::count_setup_step_of("cancelled", &c.agent);
        }
        self.connect_task = None;
        self.connect = None;
        self.end_free_start(None);
        cx.notify();
    }

    /// "Do it in a terminal": the old way, for an install or sign-in that wants one.
    pub fn connect_in_terminal(&mut self, agent: &AgentId, cx: &mut Context<Self>) {
        let Some(setup) = trek_core::catalog::agent_setup(&agent.key()) else {
            return;
        };
        crate::privacy::count_setup_step_of("terminal", agent);
        let installed = self
            .agents
            .iter()
            .any(|a| a.agent == *agent && a.availability != Availability::NotInstalled);
        self.connect = None;
        self.connect_task = None;
        self.end_free_start(None);
        if installed {
            cx.emit(WorkspaceEvent::RunInTerminal {
                command: setup.login.to_string(),
                cwd: None,
            });
        } else {
            self.install_agent(setup.install, cx);
        }
        cx.notify();
    }

    fn connect_failed(&mut self, why: Said, cx: &mut Context<Self>) {
        if let Some(c) = self.connect.as_mut() {
            crate::privacy::count_setup_step_of("failed", &c.agent);
            c.stage = Stage::Failed(why);
        }
        self.end_free_start(None);
        self.connect_task = None;
        cx.notify();
    }

    /// The agent the panel set up is ready: it's what new threads start with. `rehearsed`: the
    /// isolated app's stand-in, which set nothing up, so the draft keeps the agent it has (or the
    /// best one that's ready) and the default is left as it was.
    fn connected(&mut self, rehearsed: bool, cx: &mut Context<Self>) {
        let Some(c) = self.connect.take() else { return };
        crate::privacy::count_setup_step_of("ready", &c.agent);
        self.end_free_start(Some(&c.agent));
        self.connect_task = None;
        self.drop_warm();
        #[cfg(feature = "shots")]
        {
            self.no_agent_demo = false;
        }
        // What's found ready, not `ready_agents`, which names Claude Code when nothing is.
        let ready = self.ready_agents_found();
        let wanted = if rehearsed {
            &self.draft_prefs.agent
        } else {
            &c.agent
        };
        let agent = if ready.contains(wanted) {
            wanted.clone()
        } else {
            match crate::setup::best_agent(&ready) {
                Some(a) => a,
                None => return,
            }
        };
        if self.draft_prefs.agent != agent {
            self.draft_prefs.agent = agent.clone();
            self.draft_prefs.model = None;
        }
        if !rehearsed && self.settings.general.default_agent != agent.key() {
            self.settings.general.default_agent = agent.key();
            // The model was the agent's before it (Start free's, say), and so was the account.
            self.settings.general.default_model = None;
            self.settings.general.default_account = None;
            self.save_settings(cx);
        }
        cx.emit(WorkspaceEvent::Toast {
            message: t!("setup-agent-ready", agent = agent.display_name()),
            undo: None,
        });
        cx.emit(WorkspaceEvent::FocusComposer);
        cx.notify();
    }

    /// The isolated app's stand-in for an install, a sign-in or "Start free": each of `lines` for
    /// a moment, as a real one prints them, nothing run, and `then` what follows it.
    fn rehearse_connect(
        &mut self,
        lines: &'static [&'static str],
        then: impl FnOnce(&mut Self, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> gpui_kit::Task<()> {
        cx.spawn(async move |this, cx| {
            for line in lines {
                let stop = this
                    .update(cx, |ws, cx| {
                        let Some(c) = ws.connect.as_mut() else {
                            return true;
                        };
                        c.line = (*line).into();
                        cx.notify();
                        false
                    })
                    .unwrap_or(true);
                if stop {
                    return;
                }
                cx.background_executor()
                    .timer(Duration::from_millis(900))
                    .await;
            }
            let _ = this.update(cx, then);
        })
    }
}

/// `line` run by the platform's shell, as a terminal would.
fn shell(line: &str) -> tokio::process::Command {
    let mut c = if cfg!(windows) {
        let mut c = trek_core::procs::async_command("powershell");
        c.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", line]);
        c
    } else if line.contains("| bash") {
        // The shell the line needs anyway, which can fail when the download does: `curl … | bash`
        // runs nothing, and ends well, without a network.
        let mut c = trek_core::procs::async_command("bash");
        c.args(["-o", "pipefail", "-c", line]);
        c
    } else {
        let mut c = trek_core::procs::async_command("/bin/sh");
        c.args(["-c", line]);
        c
    };
    c.env("PATH", trek_core::detect::login_path());
    c
}

/// Run the install line `install` for the connect panel. One that runs npm gets Trek's own Node.js
/// first on a computer without it, as it does in Settings (`node_setup`).
async fn install_for_panel(
    this: &gpui_kit::WeakEntity<Workspace>,
    install: &str,
    cx: &mut gpui_kit::AsyncApp,
) -> Result<(), Said> {
    use trek_core::node;
    let mut command = shell(install);
    if node::needs_node(install) {
        if node::find_npm().is_none() {
            node_for_panel(this, cx).await?;
        }
        command.envs(node::setup_env());
    }
    run_for_panel(this, command, cx).await
}

/// Put Trek's own Node.js in place, saying on the panel how far it's got.
async fn node_for_panel(
    this: &gpui_kit::WeakEntity<Workspace>,
    cx: &mut gpui_kit::AsyncApp,
) -> Result<(), Said> {
    let (tx, rx) = async_channel::unbounded::<Out>();
    trek_core::runtime().spawn(async move {
        let lines = tx.clone();
        let progress = move |p: trek_core::node::Progress| {
            let _ = lines.try_send(Out::Line(p.said()));
        };
        // The panel's Cancel, or Trek closing, ends the download.
        let closed = async {
            while !tx.is_closed() {
                tokio::time::sleep(Duration::from_millis(500)).await;
            }
        };
        let done = tokio::select! {
            done = trek_core::node::install(&progress) => done,
            _ = closed => return,
        };
        let done = done.map(drop).map_err(|e| {
            tracing::warn!("installing Node.js: {e:#}");
            said!("setup-node-failed", error = e.to_string())
        });
        let _ = tx.send(Out::Done(done)).await;
    });
    while let Ok(out) = rx.recv().await {
        match out {
            Out::Line(line) => this
                .update(cx, |ws, cx| {
                    if let Some(c) = ws.connect.as_mut() {
                        c.line = line;
                        cx.notify();
                    }
                })
                .map_err(|_| said!("setup-trek-closed"))?,
            Out::Done(done) => return done,
        }
    }
    Err(said!("setup-stopped"))
}

/// The sign-in line `login` ("claude auth login") with its program at `path` where the scan
/// found it, run directly.
fn with_program(login: &str, path: Option<&std::path::Path>) -> tokio::process::Command {
    let mut words = login.split_whitespace();
    let program = words.next().unwrap_or_default();
    let mut c = match path {
        Some(p) => trek_core::procs::async_command(p),
        None => trek_core::procs::async_command(program),
    };
    c.args(words);
    c.env("PATH", trek_core::detect::login_path());
    c
}

/// Run `command` for the connect panel: its output shown a line at a time (and a sign-in page
/// it prints offered), stopped when the panel's task goes or after `CONNECT_LIMIT`.
async fn run_for_panel(
    this: &gpui_kit::WeakEntity<Workspace>,
    mut command: tokio::process::Command,
    cx: &mut gpui_kit::AsyncApp,
) -> Result<(), Said> {
    use tokio::io::AsyncBufReadExt as _;
    command
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true);
    let (tx, rx) = async_channel::unbounded::<Out>();
    trek_core::runtime().spawn(async move {
        let mut child = match command.spawn() {
            Ok(c) => c,
            Err(e) => {
                let _ = tx.send(Out::Done(Err(e.to_string().into()))).await;
                return;
            }
        };
        let lines = |r: Option<Box<dyn tokio::io::AsyncRead + Unpin + Send>>| {
            let tx = tx.clone();
            async move {
                let Some(r) = r else { return };
                let mut lines = tokio::io::BufReader::new(r).lines();
                while let Ok(Some(l)) = lines.next_line().await {
                    if tx.send(Out::Line(l.into())).await.is_err() {
                        break;
                    }
                }
            }
        };
        let out = lines(child.stdout.take().map(|s| Box::new(s) as _));
        let err = lines(child.stderr.take().map(|s| Box::new(s) as _));
        let closed = {
            let tx = tx.clone();
            async move {
                while !tx.is_closed() {
                    tokio::time::sleep(Duration::from_millis(500)).await;
                }
            }
        };
        let done = tokio::select! {
            status = async {
                let (_, _, status) = tokio::join!(out, err, child.wait());
                status
            } => match status {
                Ok(s) if s.success() => Ok(()),
                Ok(s) => Err(match s.code() {
                    Some(code) => said!("setup-exited", code = code),
                    None => said!("setup-stopped"),
                }),
                Err(e) => Err(e.to_string().into()),
            },
            _ = tokio::time::sleep(CONNECT_LIMIT) => Err(said!("setup-too-long")),
            // The panel's Cancel, or Trek closing: the process ends with `child` (kill_on_drop).
            _ = closed => return,
        };
        let _ = tx.send(Out::Done(done)).await;
    });
    while let Ok(out) = rx.recv().await {
        match out {
            Out::Line(line) => {
                let line = trek_core::agent_update::strip_ansi(&line)
                    .trim()
                    .to_string();
                if line.is_empty() {
                    continue;
                }
                let alive = this.update(cx, |ws, cx| {
                    if let Some(c) = ws.connect.as_mut() {
                        if c.url.is_none() {
                            c.url = crate::setup::first_url(&line);
                        }
                        c.line = line.into();
                        cx.notify();
                    }
                });
                if alive.is_err() {
                    return Err(said!("setup-trek-closed"));
                }
            }
            Out::Done(done) => return done,
        }
    }
    Err(said!("setup-stopped"))
}

/// Wait until OpenCode has answered Trek (`probe_acp_agents`, after the scan that found it): an
/// agent that hasn't isn't offered in the message box.
async fn opencode_answers(
    this: &gpui_kit::WeakEntity<Workspace>,
    cx: &mut gpui_kit::AsyncApp,
) -> Result<(), Said> {
    let key = crate::setup::free_agent().key();
    for _ in 0..240 {
        let said = this
            .read_with(cx, |ws, _| match ws.acp_info.get(&key) {
                Some(Ok(info)) if info.needs_auth => Some(Err(said!("setup-needs-sign-in"))),
                Some(Ok(_)) => Some(Ok(())),
                Some(Err(e)) => Some(Err(said!("setup-not-started", error = e))),
                None => None,
            })
            .map_err(|_| said!("setup-trek-closed"))?;
        if let Some(said) = said {
            return said;
        }
        cx.background_executor()
            .timer(Duration::from_millis(250))
            .await;
    }
    Err(said!("setup-start-late"))
}

/// Look for agents again and wait for the scan: where `agent` stands now.
async fn look_again(
    this: &gpui_kit::WeakEntity<Workspace>,
    agent: &AgentId,
    cx: &mut gpui_kit::AsyncApp,
) -> Option<Availability> {
    this.update(cx, |ws, cx| ws.detect_agents(cx)).ok()?;
    loop {
        cx.background_executor()
            .timer(Duration::from_millis(400))
            .await;
        let (detecting, found) = this
            .read_with(cx, |ws, _| {
                (
                    ws.detecting,
                    ws.agents
                        .iter()
                        .find(|a| a.agent == *agent)
                        .map(|a| a.availability.clone()),
                )
            })
            .ok()?;
        if !detecting {
            return found;
        }
    }
}
