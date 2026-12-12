//! Settings › Connections › Password managers (`trek_core::secrets`): Trek's own Keychain
//! store, 1Password, Bitwarden and Bitwarden Secrets Manager, as rows of the same shape as the
//! apps above, each with a sheet that sets it up; and Activity, the audit log and the grants.
//!
//! Agents name a secret by reference and Trek fetches it after the user's yes on the thread's
//! card; they never see a value. Tokens typed here go to the build-tied Keychain and nowhere
//! else; Bitwarden's master password goes to `bw unlock` and its session key stays in Trek's
//! memory until it quits. Apple's Passwords app has no way in for other apps, so it has no row.

use super::connections::Tone;
use super::{Probe, SettingsView};
use crate::scale::text;
use crate::workspace::{Workspace, WorkspaceEvent};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, IconName, Sizable as _, WindowExt as _, h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use trek_core::secrets::grants::{self, Grant};
use trek_core::secrets::providers::{self, Bitwarden, BitwardenSecrets, OnePassword};
use trek_core::secrets::{Provider, audit};
use zeroize::Zeroizing;

/// Where each provider's CLI is explained and downloaded (its own docs).
pub(crate) fn install_page(provider: Provider) -> &'static str {
    match provider {
        Provider::Trek => "",
        Provider::OnePassword => "https://developer.1password.com/docs/cli/get-started/",
        Provider::Bitwarden => "https://bitwarden.com/help/cli/",
        Provider::BitwardenSecrets => "https://bitwarden.com/help/secrets-manager-cli/",
    }
}

/// What agents do with each, as its row says.
pub(crate) fn about(provider: Provider) -> &'static str {
    match provider {
        Provider::Trek => "Secrets kept in Trek alone. Agents use them as keychain://NAME.",
        Provider::OnePassword => {
            "Agents use your logins and keys as op://vault/item/field. 1Password asks you to unlock it itself."
        }
        Provider::Bitwarden => "Agents use your vault as bw://item/field while it's unlocked.",
        Provider::BitwardenSecrets => {
            "Agents use your machine account's secrets as bws://<secret id>."
        }
    }
}

/// What the rows read off the main thread.
#[derive(Debug, Clone)]
pub(crate) struct ManagersProbe {
    pub one_password: OnePassword,
    pub bitwarden: Bitwarden,
    pub bitwarden_secrets: BitwardenSecrets,
    /// The CLIs Trek can install itself here (`providers::installer`), and with what.
    pub installers: Vec<(Provider, providers::Installer)>,
    /// Each of Trek's own secrets: whether this build can read it (`None`: another build saved it).
    pub keychain: Vec<(String, Option<bool>)>,
}

impl ManagersProbe {
    fn read(names: Vec<String>) -> Self {
        ManagersProbe {
            one_password: providers::one_password(),
            bitwarden: providers::bitwarden(),
            bitwarden_secrets: providers::bitwarden_secrets(),
            installers: Provider::ALL
                .into_iter()
                .filter_map(|p| providers::installer(p).map(|i| (p, i)))
                .collect(),
            keychain: names
                .into_iter()
                .map(|n| {
                    let has = providers::keychain_has(&n);
                    (n, has)
                })
                .collect(),
        }
    }
}

/// The section's state on the Settings view.
#[derive(Default)]
pub(crate) struct ManagersRow {
    pub(super) probe: Probe<ManagersProbe>,
    /// Something being saved, removed, unlocked or checked.
    busy: bool,
    /// Why the last step didn't go through, for the sheet.
    pub(crate) error: Option<String>,
    /// A CLI being installed (`providers::install`).
    pub(crate) installing: Option<Provider>,
    /// Why the last install didn't go, for its row and sheet.
    pub(crate) install_failed: Option<(Provider, String)>,
}

impl ManagersProbe {
    /// How Trek installs `provider`'s CLI here, if it can.
    pub(crate) fn installer(&self, provider: Provider) -> Option<providers::Installer> {
        self.installers
            .iter()
            .find(|(p, _)| *p == provider)
            .map(|(_, i)| *i)
    }

    /// Whether `provider`'s CLI is on this computer (Trek's own store needs none).
    pub(crate) fn installed(&self, provider: Provider) -> bool {
        match provider {
            Provider::Trek => true,
            Provider::OnePassword => self.one_password != OnePassword::NotInstalled,
            Provider::Bitwarden => self.bitwarden != Bitwarden::NotInstalled,
            Provider::BitwardenSecrets => self.bitwarden_secrets != BitwardenSecrets::NotInstalled,
        }
    }
}

/// A row's status line: its state in a word or two, then what else is known.
pub(crate) fn status(
    provider: Provider,
    probe: Option<&ManagersProbe>,
    on: bool,
) -> (Tone, String, Option<String>) {
    let Some(p) = probe else {
        return (Tone::Quiet, "Checking…".into(), None);
    };
    let off = |what: String| (Tone::Quiet, "Off".to_string(), Some(what));
    match provider {
        Provider::Trek => match p.keychain.len() {
            0 => (Tone::Quiet, "No secrets yet".into(), None),
            n => {
                let names: Vec<&str> = p.keychain.iter().map(|(n, _)| n.as_str()).collect();
                let locked = p.keychain.iter().filter(|(_, h)| h.is_none()).count();
                if locked > 0 {
                    (
                        Tone::NeedsYou,
                        "Allow access".into(),
                        Some(format!("Another build of Trek saved {locked} of them")),
                    )
                } else {
                    (
                        Tone::Good,
                        if n == 1 {
                            "1 secret".into()
                        } else {
                            format!("{n} secrets")
                        },
                        Some(names.join(", ")),
                    )
                }
            }
        },
        Provider::OnePassword => match &p.one_password {
            OnePassword::NotInstalled => (
                Tone::Quiet,
                "Not installed".into(),
                Some("Trek uses 1Password's CLI (op)".into()),
            ),
            OnePassword::TokenLocked => (
                Tone::NeedsYou,
                "Allow access".into(),
                Some("Another build of Trek saved the service account's token".into()),
            ),
            OnePassword::ServiceAccount(Err(why)) => (
                Tone::Bad,
                "Service account refused".into(),
                Some(why.clone()),
            ),
            OnePassword::ServiceAccount(Ok(url)) if !on => off(format!("Service account on {url}")),
            OnePassword::ServiceAccount(Ok(url)) => (
                Tone::Good,
                "Connected".into(),
                Some(format!("Service account on {url}")),
            ),
            OnePassword::DesktopApp(accounts) if accounts.is_empty() => (
                Tone::NeedsYou,
                "Turn on CLI integration".into(),
                Some(
                    "In the 1Password app: Settings › Developer › Integrate with 1Password CLI"
                        .into(),
                ),
            ),
            OnePassword::DesktopApp(accounts) if !on => off(accounts.join(", ")),
            OnePassword::DesktopApp(accounts) => {
                (Tone::Good, "Connected".into(), Some(accounts.join(", ")))
            }
        },
        Provider::Bitwarden => match &p.bitwarden {
            Bitwarden::NotInstalled => (
                Tone::Quiet,
                "Not installed".into(),
                Some("Trek uses Bitwarden's CLI (bw)".into()),
            ),
            Bitwarden::LoggedOut => (
                Tone::NeedsYou,
                "Log in".into(),
                Some("Log in to Bitwarden's CLI on this computer".into()),
            ),
            Bitwarden::Locked(email) => (
                Tone::NeedsYou,
                "Locked".into(),
                Some(format!("{email} · unlock it for agents until Trek quits")),
            ),
            Bitwarden::Unlocked(email) if !on => {
                off(format!("{email} · unlocked until Trek quits"))
            }
            Bitwarden::Unlocked(email) => (
                Tone::Good,
                "Unlocked".into(),
                Some(format!("{email} · until Trek quits")),
            ),
            Bitwarden::Problem(why) => {
                (Tone::Bad, "Can't read Bitwarden".into(), Some(why.clone()))
            }
        },
        Provider::BitwardenSecrets => match &p.bitwarden_secrets {
            BitwardenSecrets::NotInstalled => (
                Tone::Quiet,
                "Not installed".into(),
                Some("Trek uses Bitwarden's Secrets Manager CLI (bws)".into()),
            ),
            BitwardenSecrets::NoToken => (
                Tone::NeedsYou,
                "Needs an access token".into(),
                Some("A machine account's access token, from Bitwarden Secrets Manager".into()),
            ),
            BitwardenSecrets::TokenLocked => (
                Tone::NeedsYou,
                "Allow access".into(),
                Some("Another build of Trek saved the access token".into()),
            ),
            BitwardenSecrets::Token(Err(why)) => {
                (Tone::Bad, "Token refused".into(), Some(why.clone()))
            }
            BitwardenSecrets::Token(Ok(n)) => {
                let projects = if *n == 1 {
                    "1 project".into()
                } else {
                    format!("{n} projects")
                };
                if on {
                    (Tone::Good, "Connected".into(), Some(projects))
                } else {
                    off(projects)
                }
            }
        },
    }
}

/// Whether agents could use `provider` were it switched on: it's set up and answering.
pub(crate) fn usable(provider: Provider, p: &ManagersProbe) -> bool {
    match provider {
        Provider::Trek => !p.keychain.is_empty(),
        Provider::OnePassword => {
            matches!(&p.one_password, OnePassword::ServiceAccount(Ok(_)))
                || matches!(&p.one_password, OnePassword::DesktopApp(a) if !a.is_empty())
        }
        Provider::Bitwarden => matches!(p.bitwarden, Bitwarden::Unlocked(_)),
        Provider::BitwardenSecrets => matches!(p.bitwarden_secrets, BitwardenSecrets::Token(Ok(_))),
    }
}

/// A provider's mark: its logo tile, or a key for Trek's own store.
fn mark(provider: Provider, cx: &App) -> AnyElement {
    let tile = |path: &'static str| {
        SettingsView::mark(
            img(SharedString::from(path)).size(px(28.)).flex_none(),
            true,
            cx,
        )
    };
    match provider {
        Provider::Trek => SettingsView::icon_mark(crate::assets::Lucide::KeyRound, cx),
        Provider::OnePassword => tile("integrations/1password.svg"),
        Provider::Bitwarden | Provider::BitwardenSecrets => tile("integrations/bitwarden.svg"),
    }
}

fn set_on(provider: Provider) -> fn(&mut trek_core::settings::Settings, bool) {
    match provider {
        Provider::Trek => |_, _| {},
        Provider::OnePassword => |s, v| s.secrets.one_password = v,
        Provider::Bitwarden => |s, v| s.secrets.bitwarden = v,
        Provider::BitwardenSecrets => |s, v| s.secrets.bitwarden_secrets = v,
    }
}

fn switch_id(provider: Provider) -> &'static str {
    match provider {
        Provider::Trek => "secrets-keychain-switch",
        Provider::OnePassword => "secrets-1password-switch",
        Provider::Bitwarden => "secrets-bitwarden-switch",
        Provider::BitwardenSecrets => "secrets-bitwarden-secrets-switch",
    }
}

impl SettingsView {
    /// Read where each provider stands, unless that's fresh or being read.
    pub(super) fn probe_password_managers(&mut self, cx: &mut Context<Self>) {
        let p = &mut self.managers.probe;
        if p.fresh || p.task.is_some() {
            return;
        }
        let names = self.workspace.read(cx).settings.secrets.keychain.clone();
        let (tx, rx) = async_channel::bounded(1);
        trek_core::runtime().spawn_blocking(move || {
            let _ = tx.send_blocking(ManagersProbe::read(names));
        });
        p.task = Some(cx.spawn(async move |this, cx| {
            let Ok(probe) = rx.recv().await else { return };
            let _ = this.update(cx, |this, cx| {
                let p = &mut this.managers.probe;
                p.value = Some(probe);
                p.fresh = true;
                p.task = None;
                cx.notify();
            });
        }));
    }

    /// Do `work` off the main thread (a CLI, the Keychain), then read every row again; its error
    /// goes on the sheet.
    pub(crate) fn managers_do(
        &mut self,
        work: impl FnOnce() -> Result<(), String> + Send + 'static,
        then: impl FnOnce(&mut Workspace, &mut Context<Workspace>) + 'static,
        cx: &mut Context<Self>,
    ) {
        if self.managers.busy {
            return;
        }
        self.managers.busy = true;
        self.managers.error = None;
        let (tx, rx) = async_channel::bounded(1);
        trek_core::runtime().spawn_blocking(move || {
            let _ = tx.send_blocking(work());
        });
        cx.spawn(async move |this, cx| {
            let done = rx
                .recv()
                .await
                .unwrap_or_else(|_| Err("Trek stopped first.".into()));
            let _ = this.update(cx, |this, cx| {
                this.managers.busy = false;
                match done {
                    Ok(()) => this.workspace.update(cx, then),
                    Err(why) => this.managers.error = Some(why),
                }
                this.managers.probe.invalidate();
                this.probe_password_managers(cx);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// Install `provider`'s CLI with its package manager, off the main thread; its row says
    /// so meanwhile, then every row is read again.
    pub(crate) fn install_manager_cli(&mut self, provider: Provider, cx: &mut Context<Self>) {
        if self.managers.installing.is_some() {
            return;
        }
        self.managers.installing = Some(provider);
        self.managers.install_failed = None;
        let (tx, rx) = async_channel::bounded(1);
        trek_core::runtime().spawn_blocking(move || {
            let _ = tx.send_blocking(providers::install(provider));
        });
        cx.spawn(async move |this, cx| {
            let done = rx
                .recv()
                .await
                .unwrap_or_else(|_| Err("Trek stopped first.".into()));
            let _ = this.update(cx, |this, cx| {
                this.managers.installing = None;
                if let Err(why) = done {
                    this.managers.install_failed = Some((provider, why));
                }
                this.managers.probe.invalidate();
                this.probe_password_managers(cx);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn manager_row(&mut self, provider: Provider, cx: &mut Context<Self>) -> AnyElement {
        let on = self.workspace.read(cx).settings.secrets.on(provider);
        let probe = self.managers.probe.value.clone();
        let installed = probe.as_ref().is_some_and(|p| p.installed(provider));
        let installer = probe.as_ref().and_then(|p| p.installer(provider));
        let installing = self.managers.installing == Some(provider);
        let (tone, words, detail) = match (&self.managers.install_failed, installer) {
            _ if installing => (
                Tone::Quiet,
                "Installing…".to_string(),
                installer.map(|i| format!("With {}", i.name)),
            ),
            (Some((p, why)), _) if *p == provider && !installed => {
                (Tone::Bad, "Couldn't install".to_string(), Some(why.clone()))
            }
            _ => status(provider, probe.as_ref(), on),
        };
        let ready = probe.as_ref().is_some_and(|p| usable(provider, p));
        let key = provider.key();
        let busy = self.managers.installing.is_some();
        let controls = h_flex()
            .gap_2()
            .when(probe.is_some() && !installed, |el| match installer {
                // One click: its package manager installs it, and the row is read again.
                Some(how) => el.child(
                    Button::new(SharedString::from(format!("secrets-{key}-install")))
                        .small()
                        .outline()
                        .icon(crate::assets::Lucide::Download)
                        .label("Install")
                        .tooltip(format!("{} {}", how.program, how.args.join(" ")))
                        .loading(installing)
                        .disabled(busy)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.install_manager_cli(provider, cx)
                        })),
                ),
                None => el.child(
                    Button::new(SharedString::from(format!("secrets-{key}-get")))
                        .small()
                        .outline()
                        .icon(crate::assets::Lucide::Download)
                        .label("Get the CLI")
                        .on_click(move |_, _, cx| cx.open_url(install_page(provider))),
                ),
            })
            .child(
                Button::new(SharedString::from(format!("secrets-{key}-setup")))
                    .small()
                    .ghost()
                    .label(match provider {
                        Provider::Trek if ready => "Manage",
                        Provider::Trek => "Add",
                        _ if ready => "Details",
                        _ => "Set up",
                    })
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open_manager_sheet(provider, window, cx)
                    })),
            )
            .when(ready && provider != Provider::Trek, |el| {
                el.child(
                    div()
                        .pl_1()
                        .child(self.switch(switch_id(provider), on, set_on(provider))),
                )
            });
        Self::integration(
            mark(provider, cx),
            provider.name(),
            about(provider),
            Self::status_line(
                SharedString::from(format!("secrets-{key}-status")),
                tone,
                words,
                detail,
                cx,
            ),
            controls,
            cx,
        )
    }

    /// The section: its rows, Activity, and what it's for.
    pub(super) fn password_managers_section(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        self.probe_password_managers(cx);
        let mut rows: Vec<AnyElement> = Provider::ALL
            .into_iter()
            .map(|p| self.manager_row(p, cx))
            .collect();
        let (events, _) = audit::read(audit::MAX_READ);
        let month = chrono::Utc::now().timestamp_millis() - 30 * 86_400_000;
        let uses = events
            .iter()
            .filter(|e| e.at > month && e.kind == Some(audit::Kind::Used))
            .count();
        let grants =
            grants::in_memory().len() + self.workspace.read(cx).settings.secrets.grants.len();
        let summary = match (uses, grants) {
            (0, 0) => "No secret used yet".to_string(),
            (u, g) => {
                let u = if u == 1 {
                    "1 use".into()
                } else {
                    format!("{u} uses")
                };
                let g = match g {
                    0 => String::new(),
                    1 => " · 1 grant".into(),
                    n => format!(" · {n} grants"),
                };
                format!("{u} in the last 30 days{g}")
            }
        };
        rows.push(Self::integration(
            Self::icon_mark(crate::assets::Lucide::ScrollText, cx),
            "Activity",
            "Every time an agent asked for a secret, who answered, and what it was used for. Grants you made per project are here too.",
            Self::status_line("secrets-activity-status", Tone::Quiet, summary, None, cx),
            Button::new("secrets-activity")
                .small()
                .ghost()
                .label("Open")
                .on_click(cx.listener(|this, _, window, cx| this.open_secrets_activity(window, cx))),
            cx,
        ));
        vec![
            Self::heading("Password managers", cx),
            Self::note(
                "Agents name a secret by where it lives (op://Dev/Stripe/test-key) and Trek fetches it after your OK on the thread's card. They never see the value: Trek runs the command itself, or hands over a file for that turn alone.",
                cx,
            ),
            crate::ui::group(rows, cx),
        ]
    }

    /// The sheet that sets `provider` up.
    pub(crate) fn open_manager_sheet(
        &mut self,
        provider: Provider,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.managers.probe.invalidate();
        self.managers.error = None;
        self.probe_password_managers(cx);
        let view = cx.entity();
        let workspace = self.workspace.clone();
        let sheet = cx.new(|cx| ManagerSheet::new(provider, view, workspace, window, cx));
        let title = match provider {
            Provider::Trek => Provider::Trek.name().to_string(),
            p => format!("Connect {}", p.name()),
        };
        window.open_dialog(cx, move |dialog, _, _| {
            let mut footer = gpui_kit::component::dialog::DialogFooter::new().gap_2();
            if provider != Provider::Trek {
                footer = footer.child(
                    Button::new("secrets-sheet-docs")
                        .ghost()
                        .label("Its CLI's docs")
                        .on_click(move |_, _, cx| cx.open_url(install_page(provider))),
                );
            }
            dialog
                .title(title.clone())
                .w(px(600.))
                .child(sheet.clone())
                .footer(
                    footer.child(
                        Button::new("secrets-sheet-done")
                            .primary()
                            .label("Done")
                            .on_click(|_, window, cx| window.close_dialog(cx)),
                    ),
                )
        });
    }

    /// Activity: the audit log, newest first, whether it holds together, and the grants.
    pub(crate) fn open_secrets_activity(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let view = cx.entity();
        let workspace = self.workspace.clone();
        let sheet = cx.new(|cx| ActivitySheet::new(view, workspace, cx));
        window.open_dialog(cx, move |dialog, _, _| {
            let csv = sheet.clone();
            dialog
                .title("Password manager activity")
                .w(px(680.))
                .child(sheet.clone())
                .footer(
                    gpui_kit::component::dialog::DialogFooter::new()
                        .gap_2()
                        .child(
                            Button::new("secrets-activity-export")
                                .ghost()
                                .label("Export CSV…")
                                .on_click(move |_, _, cx| csv.update(cx, |s, cx| s.export(cx))),
                        )
                        .child(
                            Button::new("secrets-activity-done")
                                .primary()
                                .label("Done")
                                .on_click(|_, window, cx| window.close_dialog(cx)),
                        ),
                )
        });
    }
}

/// The sheet for one provider: its steps, each checked once done.
pub(crate) struct ManagerSheet {
    provider: Provider,
    settings: Entity<SettingsView>,
    workspace: Entity<Workspace>,
    /// A name (Trek's store), or a token or master password (masked).
    first: Entity<InputState>,
    /// A value (Trek's store), masked.
    second: Entity<InputState>,
    _subs: Vec<Subscription>,
}

impl ManagerSheet {
    fn new(
        provider: Provider,
        settings: Entity<SettingsView>,
        workspace: Entity<Workspace>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let placeholder = match provider {
            Provider::Trek => "Name, like GITHUB_TOKEN",
            Provider::OnePassword => "Service account token (ops_…)",
            Provider::Bitwarden => "Master password",
            Provider::BitwardenSecrets => "Access token",
        };
        let first = cx.new(|cx| {
            let s = InputState::new(window, cx).placeholder(placeholder);
            if provider == Provider::Trek {
                s
            } else {
                s.masked(true)
            }
        });
        let second = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Value")
                .masked(true)
        });
        let subs = vec![
            cx.observe(&settings, |_, _, cx| cx.notify()),
            cx.observe(&workspace, |_, _, cx| cx.notify()),
            cx.subscribe(&first, |_, _, _: &InputEvent, cx| cx.notify()),
            cx.subscribe(&second, |_, _, _: &InputEvent, cx| cx.notify()),
        ];
        Self {
            provider,
            settings,
            workspace,
            first,
            second,
            _subs: subs,
        }
    }

    fn typed(input: &Entity<InputState>, cx: &App) -> String {
        input.read(cx).value().to_string()
    }

    fn clear(&self, window: &mut Window, cx: &mut Context<Self>) {
        for input in [&self.first, &self.second] {
            input.update(cx, |s, cx| s.set_value("", window, cx));
        }
    }

    /// Save what's typed: a secret, a token, or unlock with the master password.
    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let first = Self::typed(&self.first, cx);
        let provider = self.provider;
        match provider {
            Provider::Trek => {
                let name = first.trim().to_string();
                let value = Zeroizing::new(Self::typed(&self.second, cx));
                let saved = name.clone();
                self.settings.update(cx, |s, cx| {
                    s.managers_do(
                        move || providers::keychain_save(&name, &value).map_err(|e| e.to_string()),
                        move |ws, cx| {
                            let list = &mut ws.settings.secrets.keychain;
                            if !list.contains(&saved) {
                                list.push(saved);
                                list.sort();
                            }
                            ws.save_settings(cx);
                        },
                        cx,
                    )
                });
            }
            Provider::OnePassword => {
                let token = Zeroizing::new(first);
                self.settings.update(cx, |s, cx| {
                    s.managers_do(
                        move || providers::one_password_save_token(&token),
                        |ws, cx| {
                            ws.settings.secrets.one_password = true;
                            ws.save_settings(cx);
                        },
                        cx,
                    )
                });
            }
            Provider::Bitwarden => {
                let password = Zeroizing::new(first);
                self.settings.update(cx, |s, cx| {
                    s.managers_do(
                        move || providers::bitwarden_unlock(password),
                        |ws, cx| {
                            ws.settings.secrets.bitwarden = true;
                            ws.save_settings(cx);
                        },
                        cx,
                    )
                });
            }
            Provider::BitwardenSecrets => {
                let token = Zeroizing::new(first);
                self.settings.update(cx, |s, cx| {
                    s.managers_do(
                        move || providers::bitwarden_secrets_save_token(&token),
                        |ws, cx| {
                            ws.settings.secrets.bitwarden_secrets = true;
                            ws.save_settings(cx);
                        },
                        cx,
                    )
                });
            }
        }
        // Typed secrets leave the fields at once, whatever happens next.
        self.clear(window, cx);
    }

    /// Forget what Trek holds for the provider: a token, the session key, or one of its secrets.
    fn forget(&mut self, name: Option<String>, cx: &mut Context<Self>) {
        let provider = self.provider;
        let listed = name.clone();
        self.settings.update(cx, |s, cx| {
            s.managers_do(
                move || {
                    match provider {
                        Provider::Trek => {
                            if let Some(n) = &name {
                                providers::keychain_remove(n)
                            }
                        }
                        Provider::OnePassword => providers::one_password_forget_token(),
                        Provider::Bitwarden => providers::bitwarden_lock(),
                        Provider::BitwardenSecrets => providers::bitwarden_secrets_forget_token(),
                    }
                    Ok(())
                },
                move |ws, cx| {
                    if let (Provider::Trek, Some(n)) = (provider, &listed) {
                        ws.settings.secrets.keychain.retain(|k| k != n);
                    }
                    // Without its token or session, it can't be on.
                    if provider != Provider::Trek {
                        ws.settings.secrets.set_on(provider, false);
                    }
                    ws.save_settings(cx);
                },
                cx,
            )
        });
    }

    fn step_rows(&self, probe: Option<&ManagersProbe>, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let provider = self.provider;
        let (busy, error, installing, install_failed) = {
            let s = self.settings.read(cx);
            (
                s.managers.busy,
                s.managers.error.clone(),
                s.managers.installing,
                s.managers.install_failed.clone(),
            )
        };
        let on = self.workspace.read(cx).settings.secrets.on(provider);
        let muted = cx.theme().muted_foreground;
        let installed = provider == Provider::Trek || probe.is_some_and(|p| p.installed(provider));
        let installer = probe.and_then(|p| p.installer(provider));
        let install_failed = install_failed
            .filter(|(p, _)| *p == provider && !installed)
            .map(|(_, why)| why);
        let ready = probe.is_some_and(|p| usable(provider, p));
        let error_line = error.map(|why| {
            #[cfg(any(test, feature = "test-support"))]
            super::shown::text(&why);
            div()
                .id("secrets-sheet-error")
                .text_size(px(text::LABEL))
                .text_color(crate::palette::red(cx))
                .child(why)
                .into_any_element()
        });
        let field = |input: &Entity<InputState>, id: &'static str| {
            div()
                .flex_1()
                .child(Input::new(input).id(id).small().mask_toggle())
        };
        let save = |label: &'static str, enabled: bool, cx: &mut Context<Self>| {
            Button::new("secrets-sheet-save")
                .small()
                .primary()
                .loading(busy)
                .disabled(!enabled || busy)
                .label(label)
                .on_click(cx.listener(|this, _, window, cx| this.save(window, cx)))
        };
        let install = SettingsView::step(
            1,
            installed,
            match provider {
                Provider::OnePassword => "Install 1Password's CLI",
                Provider::Bitwarden => "Install Bitwarden's CLI",
                _ => "Install Bitwarden's Secrets Manager CLI",
            },
            match (&install_failed, installer) {
                _ if installed => "It's on this computer.".to_string(),
                _ if installing == Some(provider) => format!(
                    "Installing {} with {}…",
                    provider.program().unwrap_or_default(),
                    installer.map_or("its package manager", |i| i.name)
                ),
                (Some(why), _) => format!("Couldn't install it: {why}"),
                (None, Some(how)) => format!(
                    "Trek runs {} itself; agents never do. Install installs it with {} ({} {}).",
                    provider.program().unwrap_or_default(),
                    how.name,
                    how.program,
                    how.args.join(" ")
                ),
                (None, None) => format!(
                    "Trek runs {} itself; agents never do. Install it, then check again.",
                    provider.program().unwrap_or_default()
                ),
            },
            (!installed).then(|| {
                let settings = self.settings.clone();
                h_flex()
                    .gap_2()
                    .when_some(installer, |el, how| {
                        el.child(
                            Button::new("secrets-sheet-install")
                                .small()
                                .primary()
                                .icon(crate::assets::Lucide::Download)
                                .label(format!("Install with {}", how.name))
                                .loading(installing == Some(provider))
                                .disabled(installing.is_some())
                                .on_click(move |_, _, cx| {
                                    settings.update(cx, |s, cx| s.install_manager_cli(provider, cx))
                                }),
                        )
                    })
                    .child(
                        Button::new("secrets-sheet-get")
                            .small()
                            .when(installer.is_some(), |b| b.ghost())
                            .when(installer.is_none(), |b| b.outline())
                            .label("How to install")
                            .on_click(move |_, _, cx| cx.open_url(install_page(provider))),
                    )
                    .child(
                        Button::new("secrets-sheet-check")
                            .small()
                            .ghost()
                            .icon(IconName::RefreshCw)
                            .label("Check again")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.settings.update(cx, |s, cx| {
                                    s.managers.probe.invalidate();
                                    s.probe_password_managers(cx);
                                })
                            })),
                    )
                    .into_any_element()
            }),
            cx,
        );
        let give = |n: usize, cx: &mut Context<Self>| {
            let workspace = self.workspace.clone();
            SettingsView::step(
                n,
                on && ready,
                "Give it to your agents",
                "Every use still asks on the thread's card, unless you allow it in a project.",
                ready.then(|| {
                    Switch::new("secrets-sheet-switch")
                        .checked(on)
                        .on_click(move |v: &bool, _, cx| {
                            let v = *v;
                            workspace.update(cx, |ws, cx| {
                                ws.settings.secrets.set_on(provider, v);
                                ws.save_settings(cx);
                            })
                        })
                        .into_any_element()
                }),
                cx,
            )
        };
        match provider {
            Provider::Trek => {
                let name = Self::typed(&self.first, cx);
                let can = trek_core::session_secrets::valid_name(name.trim())
                    && !Self::typed(&self.second, cx).is_empty();
                let saved = probe.map(|p| p.keychain.clone()).unwrap_or_default();
                let mut out = vec![
                    v_flex()
                        .gap_2()
                        .child(SettingsView::step(
                            1,
                            !saved.is_empty(),
                            "Add a secret",
                            format!("Its value goes to {} and nowhere else. Agents use it as keychain://NAME, after your OK each time.", crate::words::words().your_credential_store),
                            None,
                            cx,
                        ))
                        .child(
                            h_flex()
                                .pl(px(32.))
                                .gap_2()
                                .child(div().w(px(190.)).child(Input::new(&self.first).id("secrets-keychain-name").small()))
                                .child(field(&self.second, "secrets-keychain-value"))
                                .child(save("Save", can, cx)),
                        )
                        .children(error_line)
                        .into_any_element(),
                ];
                if !saved.is_empty() {
                    let rows =
                        saved.into_iter().enumerate().map(|(i, (name, has))| {
                            let gone = name.clone();
                            h_flex()
                                .w_full()
                                .gap_2()
                                .py(px(4.))
                                .child(
                                    div()
                                        .flex_1()
                                        .font_family(cx.theme().mono_font_family.clone())
                                        .text_size(px(text::LABEL))
                                        .child(format!("keychain://{name}")),
                                )
                                .child(div().text_size(px(text::LABEL)).text_color(muted).child(
                                    match has {
                                        Some(true) => "Saved",
                                        Some(false) => "Missing",
                                        None => "Saved by another build",
                                    },
                                ))
                                .child(
                                    Button::new(SharedString::from(format!(
                                        "secrets-keychain-remove-{i}"
                                    )))
                                    .small()
                                    .ghost()
                                    .label("Remove")
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        let name = gone.clone();
                                        let listed = name.clone();
                                        this.settings.update(cx, |s, cx| {
                                            s.managers_do(
                                                move || {
                                                    providers::keychain_remove(&name);
                                                    Ok(())
                                                },
                                                move |ws, cx| {
                                                    ws.settings
                                                        .secrets
                                                        .keychain
                                                        .retain(|n| *n != listed);
                                                    ws.save_settings(cx);
                                                },
                                                cx,
                                            )
                                        });
                                    })),
                                )
                                .into_any_element()
                        });
                    out.push(v_flex().pl(px(32.)).children(rows).into_any_element());
                }
                out
            }
            Provider::OnePassword => {
                let state = probe.map(|p| p.one_password.clone());
                let token = matches!(
                    state,
                    Some(OnePassword::ServiceAccount(_) | OnePassword::TokenLocked)
                );
                let desktop_ok =
                    matches!(&state, Some(OnePassword::DesktopApp(a)) if !a.is_empty());
                let connect_detail = match &state {
                    Some(OnePassword::ServiceAccount(Ok(url))) => format!("A service account on {url}, its token in {}. It reaches only the vaults it was given.", crate::words::words().your_credential_store),
                    Some(OnePassword::ServiceAccount(Err(why))) => format!("1Password refused the service account: {why}"),
                    Some(OnePassword::DesktopApp(a)) if !a.is_empty() => format!("Through the 1Password app: {}. It asks you to unlock it ({}) the first time a use you allowed reaches it.", a.join(", "), unlock_word()),
                    _ => "In the 1Password app, open Settings › Developer and turn on Integrate with 1Password CLI. Or use a service account below, for vaults you share with agents.".to_string(),
                };
                vec![
                    install,
                    v_flex()
                        .gap_2()
                        .child(SettingsView::step(
                            2,
                            desktop_ok || matches!(state, Some(OnePassword::ServiceAccount(Ok(_)))),
                            "Connect",
                            connect_detail,
                            installed.then(|| {
                                Button::new("secrets-sheet-recheck")
                                    .small()
                                    .ghost()
                                    .icon(IconName::RefreshCw)
                                    .label("Check again")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.settings.update(cx, |s, cx| {
                                            s.managers.probe.invalidate();
                                            s.probe_password_managers(cx);
                                        })
                                    }))
                                    .into_any_element()
                            }),
                            cx,
                        ))
                        .child(
                            h_flex()
                                .pl(px(32.))
                                .gap_2()
                                .when(!token, |el| {
                                    let can = !Self::typed(&self.first, cx).trim().is_empty();
                                    el.child(field(&self.first, "secrets-1password-token"))
                                        .child(save("Use service account", can && installed, cx))
                                })
                                .when(token, |el| {
                                    el.child(
                                        Button::new("secrets-1password-forget")
                                            .small()
                                            .ghost()
                                            .loading(busy)
                                            .label("Remove the service account")
                                            .on_click(
                                                cx.listener(|this, _, _, cx| this.forget(None, cx)),
                                            ),
                                    )
                                }),
                        )
                        .children(error_line)
                        .into_any_element(),
                    give(3, cx),
                ]
            }
            Provider::Bitwarden => {
                let state = probe.map(|p| p.bitwarden.clone());
                let logged_in =
                    matches!(state, Some(Bitwarden::Locked(_) | Bitwarden::Unlocked(_)));
                let unlocked = matches!(state, Some(Bitwarden::Unlocked(_)));
                let workspace = self.workspace.clone();
                vec![
                    install,
                    SettingsView::step(
                        2,
                        logged_in,
                        "Log in",
                        match &state {
                            Some(Bitwarden::Locked(e) | Bitwarden::Unlocked(e)) => format!("Logged in as {e}."),
                            _ => "Log in to Bitwarden's CLI in Trek's terminal, with your own email and two-step login. Then check again.".into(),
                        },
                        (installed && !logged_in).then(|| {
                            Button::new("secrets-bitwarden-login")
                                .small()
                                .outline()
                                .label("Log in…")
                                .on_click(move |_, _, cx| {
                                    workspace.update(cx, |_, cx| {
                                        cx.emit(WorkspaceEvent::RunInTerminal {
                                            command: "bw login".into(),
                                            cwd: None,
                                        })
                                    })
                                })
                                .into_any_element()
                        }),
                        cx,
                    ),
                    v_flex()
                        .gap_2()
                        .child(SettingsView::step(
                            3,
                            unlocked,
                            "Unlock for this run of Trek",
                            if unlocked {
                                "Unlocked until Trek quits or you lock it. Trek keeps the session in memory only."
                            } else {
                                "Your master password goes to Bitwarden's CLI and isn't kept. Its session stays in Trek's memory until Trek quits."
                            },
                            None,
                            cx,
                        ))
                        .child(
                            h_flex()
                                .pl(px(32.))
                                .gap_2()
                                .when(!unlocked, |el| {
                                    let can = !Self::typed(&self.first, cx).is_empty();
                                    el.child(field(&self.first, "secrets-bitwarden-password"))
                                        .child(save("Unlock", can && logged_in, cx))
                                })
                                .when(unlocked, |el| {
                                    el.child(
                                        Button::new("secrets-bitwarden-lock")
                                            .small()
                                            .outline()
                                            .label("Lock")
                                            .on_click(cx.listener(|this, _, _, cx| this.forget(None, cx))),
                                    )
                                }),
                        )
                        .children(error_line)
                        .into_any_element(),
                    give(4, cx),
                ]
            }
            Provider::BitwardenSecrets => {
                let state = probe.map(|p| p.bitwarden_secrets.clone());
                let token = matches!(
                    state,
                    Some(BitwardenSecrets::Token(_) | BitwardenSecrets::TokenLocked)
                );
                vec![
                    install,
                    v_flex()
                        .gap_2()
                        .child(SettingsView::step(
                            2,
                            matches!(state, Some(BitwardenSecrets::Token(Ok(_)))),
                            "Access token",
                            match &state {
                                Some(BitwardenSecrets::Token(Ok(n))) => format!("Kept in {}. It reaches {n} project{}.", crate::words::words().your_credential_store, if *n == 1 { "" } else { "s" }),
                                Some(BitwardenSecrets::Token(Err(why))) => format!("Bitwarden refused it: {why}"),
                                _ => format!("Make a machine account in Bitwarden Secrets Manager, give it the projects agents may use, and paste its access token. Trek keeps it in {}.", crate::words::words().your_credential_store),
                            },
                            None,
                            cx,
                        ))
                        .child(
                            h_flex()
                                .pl(px(32.))
                                .gap_2()
                                .when(!token, |el| {
                                    let can = !Self::typed(&self.first, cx).trim().is_empty();
                                    el.child(field(&self.first, "secrets-bws-token"))
                                        .child(save("Save token", can && installed, cx))
                                })
                                .when(token, |el| {
                                    el.child(
                                        Button::new("secrets-bws-forget")
                                            .small()
                                            .ghost()
                                            .loading(busy)
                                            .label("Remove the token")
                                            .on_click(cx.listener(|this, _, _, cx| this.forget(None, cx))),
                                    )
                                }),
                        )
                        .children(error_line)
                        .into_any_element(),
                    give(3, cx),
                ]
            }
        }
    }
}

/// How the 1Password app asks to be unlocked, here.
fn unlock_word() -> &'static str {
    if cfg!(target_os = "macos") {
        "Touch ID or your password"
    } else if cfg!(windows) {
        "Windows Hello or your password"
    } else {
        "your password or your system's unlock"
    }
}

/// What every provider's sheet ends with: how a use goes.
pub(crate) const HOW_IT_WORKS: &str = "An agent names a secret by reference. Trek shows you the reference, the whole command and the agent's reason on the thread's card (and your phone), and fetches the value only after you allow it, once or in that project for an hour, until Trek quits, or always. Trek runs the command itself and takes the value out of what comes back. Every request and answer is in Activity.";

impl Render for ManagerSheet {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let probe = self.settings.read(cx).managers.probe.value.clone();
        let on = self.workspace.read(cx).settings.secrets.on(self.provider);
        let (tone, words, detail) = status(self.provider, probe.as_ref(), on);
        let muted = cx.theme().muted_foreground;
        #[cfg(any(test, feature = "test-support"))]
        super::shown::text(HOW_IT_WORKS);
        let room = (window.viewport_size().height - px(220.)).max(px(240.));
        let header = h_flex().gap(px(12.)).child(mark(self.provider, cx)).child(
            v_flex()
                .min_w_0()
                .child(
                    div()
                        .text_size(px(text::BODY))
                        .text_color(muted)
                        .child(about(self.provider)),
                )
                .child(SettingsView::status_line(
                    "secrets-sheet-status",
                    tone,
                    words,
                    detail,
                    cx,
                )),
        );
        v_flex()
            .id("secrets-sheet")
            .test_support()
            .max_h(room)
            .overflow_y_scroll()
            .gap_4()
            .child(header)
            .children(self.step_rows(probe.as_ref(), cx))
            .child(
                div()
                    .text_size(px(text::LABEL))
                    .line_height(relative(1.5))
                    .text_color(muted)
                    .child(HOW_IT_WORKS),
            )
    }
}

/// Activity: the audit log and the grants.
pub(crate) struct ActivitySheet {
    workspace: Entity<Workspace>,
    events: Vec<audit::Event>,
    integrity: audit::Integrity,
    /// What the export did.
    said: Option<String>,
    _subs: Vec<Subscription>,
}

impl ActivitySheet {
    fn new(
        settings: Entity<SettingsView>,
        workspace: Entity<Workspace>,
        cx: &mut Context<Self>,
    ) -> Self {
        let (events, integrity) = audit::read(200);
        Self {
            _subs: vec![
                cx.observe(&settings, |_, _, cx| cx.notify()),
                cx.observe(&workspace, |this, _, cx| {
                    let (events, integrity) = audit::read(200);
                    this.events = events;
                    this.integrity = integrity;
                    cx.notify()
                }),
            ],
            workspace,
            events,
            integrity,
            said: None,
        }
    }

    fn export(&mut self, cx: &mut Context<Self>) {
        let dir = trek_core::paths::home().join("Downloads");
        let dir = if dir.is_dir() {
            dir
        } else {
            std::env::temp_dir()
        };
        let asked = cx.prompt_for_new_path(&dir, Some("Trek secret activity.csv"));
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(path))) = asked.await else {
                return;
            };
            let written = cx
                .background_spawn({
                    let path = path.clone();
                    async move {
                        trek_private::write(&path, audit::csv().as_bytes())
                            .map_err(|e| e.to_string())
                    }
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.said = Some(match written {
                    Ok(()) => format!("Exported to {}.", path.display()),
                    Err(e) => format!("The export failed: {e}"),
                });
                cx.notify();
            });
        })
        .detach();
    }
}

/// When an event happened, as the list shows it.
fn when(at: i64) -> String {
    chrono::DateTime::from_timestamp_millis(at)
        .map(|t| {
            t.with_timezone(&chrono::Local)
                .format("%b %-d, %H:%M")
                .to_string()
        })
        .unwrap_or_default()
}

/// What the log's state says, if anything is wrong with it.
pub(crate) fn integrity_line(i: &audit::Integrity) -> Option<&'static str> {
    match i {
        audit::Integrity::Intact | audit::Integrity::Empty => None,
        audit::Integrity::Broken(_) => {
            Some("The log was changed outside Trek: a line doesn't follow from the one before it.")
        }
        audit::Integrity::Truncated => Some(
            "The log was cut short or replaced outside Trek: its last lines aren't the ones Trek wrote.",
        ),
        audit::Integrity::Unchecked => {
            Some("Another build of Trek wrote the log last, so its end couldn't be checked.")
        }
    }
}

impl Render for ActivitySheet {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let muted = theme.muted_foreground;
        let ws = self.workspace.read(cx);
        let mut grants_now: Vec<Grant> = grants::in_memory();
        grants_now.extend(ws.settings.secrets.grants.iter().cloned());
        let project_name = |id: &str| {
            ws.projects
                .iter()
                .find(|p| p.id == id)
                .map(|p| p.name.clone())
                .unwrap_or_else(|| "a project".into())
        };
        let grant_rows: Vec<AnyElement> = grants_now
            .iter()
            .enumerate()
            .map(|(i, g)| {
                let how = match (g.until, g.seal.is_empty()) {
                    (Some(_), _) => "for an hour",
                    (None, true) => "until Trek quits",
                    (None, false) => "always",
                };
                let to = match &g.hosts {
                    Some(h) if h.is_empty() => " · to no host a command names".to_string(),
                    Some(h) => format!(" · to {}", h.join(", ")),
                    None => String::new(),
                };
                let line = format!("{} in {} · {how}{to}", g.pattern, project_name(&g.project));
                let grant = g.clone();
                let workspace = self.workspace.clone();
                h_flex()
                    .w_full()
                    .gap_2()
                    .py(px(3.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(text::LABEL))
                            .child(line),
                    )
                    .child(
                        Button::new(SharedString::from(format!("secrets-grant-revoke-{i}")))
                            .small()
                            .ghost()
                            .label("Revoke")
                            .on_click(move |_, _, cx| {
                                workspace.update(cx, |ws, cx| ws.secret_revoke(&grant, cx))
                            }),
                    )
                    .into_any_element()
            })
            .collect();
        let event_rows: Vec<AnyElement> = self
            .events
            .iter()
            .enumerate()
            .map(|(i, e)| {
                let kind = e.kind.map(audit::Kind::label).unwrap_or("Event");
                let what = e.references.join(", ");
                let mut more: Vec<String> = vec![];
                if !e.thread_title.is_empty() {
                    more.push(e.thread_title.clone());
                }
                if !e.agent.is_empty() {
                    more.push(e.agent.clone());
                }
                if !e.by.is_empty() {
                    more.push(e.by.clone());
                }
                if !e.detail.is_empty() {
                    more.push(e.detail.clone());
                }
                v_flex()
                    .id(SharedString::from(format!("secrets-event-{i}")))
                    .w_full()
                    .py(px(5.))
                    .border_b_1()
                    .border_color(theme.foreground.opacity(0.06))
                    .child(
                        h_flex()
                            .gap_2()
                            .text_size(px(text::LABEL))
                            .child(
                                div()
                                    .w(px(92.))
                                    .flex_none()
                                    .text_color(muted)
                                    .child(when(e.at)),
                            )
                            .child(
                                div()
                                    .w(px(88.))
                                    .flex_none()
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(kind),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .font_family(theme.mono_font_family.clone())
                                    .child(what),
                            ),
                    )
                    .when(!more.is_empty() || !e.command.is_empty(), |el| {
                        el.child(
                            div()
                                .pl(px(188.))
                                .text_size(px(text::META))
                                .text_color(muted)
                                .child(
                                    [
                                        (!e.command.is_empty()).then(|| {
                                            format!(
                                                "$ {}",
                                                trek_core::approval_text::shown(&e.command)
                                            )
                                        }),
                                        (!more.is_empty()).then(|| more.join(" · ")),
                                    ]
                                    .into_iter()
                                    .flatten()
                                    .collect::<Vec<_>>()
                                    .join("\n"),
                                ),
                        )
                    })
                    .into_any_element()
            })
            .collect();
        let room = (window.viewport_size().height - px(220.)).max(px(240.));
        v_flex()
            .id("secrets-activity-sheet")
            .test_support()
            .max_h(room)
            .overflow_y_scroll()
            .gap_3()
            .when_some(integrity_line(&self.integrity), |el, line| {
                el.child(
                    div()
                        .id("secrets-activity-tampered")
                        .test_support()
                        .text_size(px(text::LABEL))
                        .text_color(crate::palette::red(cx))
                        .child(line),
                )
            })
            .child(
                div()
                    .text_size(px(text::BODY))
                    .font_weight(FontWeight::MEDIUM)
                    .child("Grants"),
            )
            .child(if grant_rows.is_empty() {
                div()
                    .text_size(px(text::LABEL))
                    .text_color(muted)
                    .child("None. A card's \"Allow in this project…\" makes one.")
                    .into_any_element()
            } else {
                v_flex().children(grant_rows).into_any_element()
            })
            .child(
                div()
                    .pt_2()
                    .text_size(px(text::BODY))
                    .font_weight(FontWeight::MEDIUM)
                    .child("Requests"),
            )
            .child(if event_rows.is_empty() {
                div()
                    .text_size(px(text::LABEL))
                    .text_color(muted)
                    .child("Nothing yet.")
                    .into_any_element()
            } else {
                v_flex().children(event_rows).into_any_element()
            })
            .when_some(self.said.clone(), |el, said| {
                el.child(
                    div()
                        .text_size(px(text::LABEL))
                        .text_color(muted)
                        .child(said),
                )
            })
    }
}

#[cfg(test)]
mod tests {
    // Not `super::*`: the gpui glob import brings its own `test` attribute.
    use super::{ManagersProbe, Tone, integrity_line, status, usable};
    use trek_core::secrets::Provider;
    use trek_core::secrets::audit;
    use trek_core::secrets::providers::{Bitwarden, BitwardenSecrets, OnePassword};

    fn probe() -> ManagersProbe {
        ManagersProbe {
            one_password: OnePassword::NotInstalled,
            bitwarden: Bitwarden::NotInstalled,
            bitwarden_secrets: BitwardenSecrets::NotInstalled,
            installers: vec![],
            keychain: vec![],
        }
    }

    #[test]
    fn each_row_says_where_it_stands_and_what_to_do_next() {
        assert_eq!(status(Provider::OnePassword, None, false).1, "Checking…");
        let mut p = probe();
        assert_eq!(
            status(Provider::OnePassword, Some(&p), false).1,
            "Not installed"
        );
        p.one_password = OnePassword::DesktopApp(vec![]);
        let (tone, words, _) = status(Provider::OnePassword, Some(&p), false);
        assert_eq!(
            (tone, words.as_str()),
            (Tone::NeedsYou, "Turn on CLI integration")
        );
        assert!(!usable(Provider::OnePassword, &p));
        p.one_password = OnePassword::DesktopApp(vec!["me@example.com on my.1password.com".into()]);
        assert!(usable(Provider::OnePassword, &p));
        assert_eq!(status(Provider::OnePassword, Some(&p), false).1, "Off");
        assert_eq!(status(Provider::OnePassword, Some(&p), true).0, Tone::Good);
        p.bitwarden = Bitwarden::Locked("me@example.com".into());
        assert_eq!(status(Provider::Bitwarden, Some(&p), true).1, "Locked");
        assert!(
            !usable(Provider::Bitwarden, &p),
            "locked: nothing to switch on"
        );
        p.bitwarden_secrets = BitwardenSecrets::Token(Ok(2));
        assert_eq!(
            status(Provider::BitwardenSecrets, Some(&p), true),
            (Tone::Good, "Connected".into(), Some("2 projects".into()))
        );
        assert_eq!(status(Provider::Trek, Some(&p), true).1, "No secrets yet");
        p.keychain = vec![("GITHUB_TOKEN".into(), Some(true))];
        assert_eq!(status(Provider::Trek, Some(&p), true).1, "1 secret");
        p.keychain.push(("OLD".into(), None));
        assert_eq!(status(Provider::Trek, Some(&p), true).1, "Allow access");
    }

    #[test]
    fn a_tampered_log_says_so() {
        assert!(integrity_line(&audit::Integrity::Intact).is_none());
        assert!(
            integrity_line(&audit::Integrity::Broken(3))
                .unwrap()
                .contains("changed")
        );
        assert!(
            integrity_line(&audit::Integrity::Truncated)
                .unwrap()
                .contains("cut short")
        );
    }
}
