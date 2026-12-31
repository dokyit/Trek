//! Deploying Muse's Worker from its settings (docs/muse.md): wrangler in a terminal of Trek's own,
//! shown right there, so the person sees it work and answers what it asks (which account, a
//! workers.dev name). The address comes from what wrangler reports, not from what's on the screen.

use super::BotsView;
use crate::panels::terminal::{Job, TerminalPanel};
use crate::scale::{radius, text};
use crate::workspace::NodeSetup;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use trek_core::bots::muse_control as control;
use trek_i18n::{Said, said, t};

/// A deploy, from the press until the Worker is turned on.
pub(super) struct Deploy {
    window: AnyWindowHandle,
    /// Where wrangler runs. None while Node.js, which it needs, is being installed.
    terminal: Option<Entity<TerminalPanel>>,
    /// How it ended: where the Worker is, or why it isn't anywhere.
    ended: Option<Result<String, Said>>,
}

impl BotsView {
    /// Deploy the Worker, or do it again. What its button does.
    fn muse_deploy(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.muse_ready_to_deploy(window, cx);
        if self.deploy.is_none() {
            return;
        }
        if !trek_core::paths::isolated() && trek_core::node::find_npm().is_none() {
            self.workspace
                .update(cx, |ws, cx| ws.install_node(None, cx));
        } else {
            self.muse_run_deploy(window, cx);
        }
    }

    /// The Worker written for a deploy that hasn't begun, or why it can't be.
    fn muse_ready_to_deploy(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.replies_error = self.workspace.update(cx, |ws, cx| ws.muse_worker(cx)).err();
        self.deploy = self.replies_error.is_none().then(|| Deploy {
            window: window.window_handle(),
            terminal: None,
            ended: None,
        });
        cx.notify();
    }

    /// Deploy pressed on a computer without Node.js, its install left to the test.
    #[cfg(any(test, feature = "test-support"))]
    pub fn muse_deploy_awaiting_node(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.muse_ready_to_deploy(window, cx);
    }

    fn muse_run_deploy(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let waits = |d: &&mut Deploy| d.terminal.is_none() && d.ended.is_none();
        let Some(deploy) = self.deploy.as_mut().filter(waits) else {
            return;
        };
        let dir = control::worker_dir();
        control::forget_deploy(&dir);
        let job = Job::Setup(control::deploy_here(&dir, cfg!(windows)));
        let ws = self.workspace.downgrade();
        let shell = self.workspace.read(cx).settings.terminal.shell.clone();
        let (view, at) = (cx.weak_entity(), deploy.window);
        let terminal = cx.new(|cx| {
            let mut t = TerminalPanel::with_command(ws, Some(dir), job, shell, cx);
            t.on_exit(move |_, cx| {
                cx.defer(move |cx| {
                    let _ = at.update(cx, |_, window, cx| {
                        view.update(cx, |this, cx| this.muse_deployed(window, cx))
                    });
                })
            });
            t
        });
        // The keys go there: wrangler may have something to ask.
        terminal.read(cx).focus_handle().focus(window, cx);
        deploy.terminal = Some(terminal);
        cx.notify();
    }

    /// Wrangler is done. The address goes in its field, for the person to check before Turn on;
    /// with the Worker on already (its key was replaced), Trek connects to it again.
    fn muse_deployed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(deploy) = self.deploy.as_mut() else {
            return;
        };
        let to = control::deployed_to(&control::worker_dir());
        let on = (self.workspace.read(cx).muse_control())
            .filter(|c| c.on)
            .map(|c| c.worker.clone());
        if let Some(address) = &to {
            self.fields.worker.set(address, window, cx);
        }
        deploy.ended = Some(match (to, &on) {
            (Some(address), Some(at)) if address != *at => {
                Err(said!("bot-muse-moved", address = address))
            }
            (to, _) => to.ok_or_else(|| said!("bot-muse-not-deployed")),
        });
        if let (Some(Ok(address)), Some(_)) = (deploy.ended.clone(), on) {
            self.muse_turn_on(&address, cx);
        }
        cx.notify();
    }

    /// Turn it on at `address`, or say what's wrong with it.
    pub(super) fn muse_turn_on(&mut self, address: &str, cx: &mut Context<Self>) {
        let done = self.workspace.update(cx, |ws, cx| ws.muse_on(address, cx));
        self.replies_error = done.err();
        if self.replies_error.is_none() {
            self.deploy = None;
        }
        cx.notify();
    }

    /// Go on once Node.js is in place; nothing of it stays once Muse is removed.
    pub(super) fn sync_deploy(&mut self, cx: &mut Context<Self>) {
        let ws = self.workspace.read(cx);
        if ws.muse_bot().is_none() {
            self.deploy = None;
        }
        let Some(deploy) = self.deploy.as_mut() else {
            return;
        };
        if deploy.terminal.is_some() || deploy.ended.is_some() {
            return;
        }
        match &ws.node_setup {
            Some(NodeSetup::Installing { .. }) => {}
            Some(NodeSetup::Failed { error, .. }) => {
                deploy.ended = Some(Err(said!("bot-muse-no-node", error = error)));
            }
            _ => {
                let (view, at) = (cx.weak_entity(), deploy.window);
                cx.defer(move |cx| {
                    let _ = at.update(cx, |_, window, cx| {
                        view.update(cx, |this, cx| this.muse_run_deploy(window, cx))
                    });
                });
            }
        }
    }

    /// Whether the person's next step is to turn it on: there's an address to check.
    pub(super) fn muse_has_address(&self, cx: &App) -> bool {
        let deployed = self
            .deploy
            .as_ref()
            .is_some_and(|d| matches!(d.ended, Some(Ok(_))));
        deployed || (self.workspace.read(cx).muse_control()).is_some_and(|c| !c.worker.is_empty())
    }

    /// Deploy (Stop, while it runs), and the command to run elsewhere.
    pub(super) fn deploy_buttons(&self, next: bool, cx: &mut Context<Self>) -> AnyElement {
        let running = self.deploy.as_ref().is_some_and(|d| d.ended.is_none());
        let copy = Button::new("muse-copy-command")
            .small()
            .ghost()
            .label(t!("bot-muse-copy-command"))
            .on_click(cx.listener(|this, _, _, cx| {
                match this.workspace.update(cx, |ws, cx| ws.muse_worker(cx)) {
                    Ok(command) => {
                        this.replies_error = None;
                        cx.write_to_clipboard(ClipboardItem::new_string(command));
                    }
                    Err(why) => this.replies_error = Some(why),
                }
                cx.notify();
            }));
        let deploy = match running {
            true => Button::new("muse-deploy-stop")
                .small()
                .outline()
                .label(t!("composer-stop"))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.deploy = None;
                    cx.notify();
                })),
            false => Button::new("muse-deploy")
                .small()
                .map(|b| if next { b.primary() } else { b.outline() })
                .label(t!("bot-muse-deploy"))
                .on_click(cx.listener(|this, _, window, cx| this.muse_deploy(window, cx))),
        };
        h_flex()
            .flex_none()
            .gap(px(6.))
            .child(copy)
            .child(deploy)
            .into_any_element()
    }

    /// The deploy as it goes, and what came of it when that's nothing.
    pub(super) fn deploy_view(&self, cx: &App) -> Vec<AnyElement> {
        let Some(deploy) = &self.deploy else {
            return vec![];
        };
        let mut out = vec![];
        if let Some(terminal) = &deploy.terminal {
            out.push(
                div()
                    .id("muse-terminal")
                    .test_support()
                    .w_full()
                    .h(px(240.))
                    .rounded(px(crate::fluent::surface(radius::CARD)))
                    .border_1()
                    .border_color(cx.theme().foreground.opacity(0.08))
                    .overflow_hidden()
                    .child(terminal.clone())
                    .into_any_element(),
            );
        } else if deploy.ended.is_none() {
            let how_far = match &self.workspace.read(cx).node_setup {
                Some(NodeSetup::Installing {
                    progress: Some(p), ..
                }) => p.said().shown().into_owned(),
                _ => t!("bot-muse-node-first"),
            };
            out.push(
                h_flex()
                    .id("muse-node")
                    .test_support()
                    .gap(px(8.))
                    .text_size(px(text::LABEL))
                    .text_color(cx.theme().muted_foreground)
                    .child(Spinner::new().xsmall().color(crate::palette::working(cx)))
                    .child(how_far)
                    .into_any_element(),
            );
        }
        if let Some(Err(why)) = &deploy.ended {
            out.push(
                div()
                    .id("muse-deploy-error")
                    .test_support()
                    .text_size(px(text::LABEL))
                    .text_color(crate::palette::failed(cx))
                    .child(why.shown().into_owned())
                    .into_any_element(),
            );
        }
        out
    }

    /// The terminal it runs in.
    #[cfg(any(test, feature = "test-support"))]
    pub fn muse_terminal(&self) -> Option<Entity<TerminalPanel>> {
        self.deploy.as_ref()?.terminal.clone()
    }
}
