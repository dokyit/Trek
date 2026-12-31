//! Settings › Passwords & Keys: what is kept where, and who uses it (`trek_core::secrets`).
//!
//! - **Your password manager**: 1Password, Bitwarden (its vault and its Secrets Manager), Doppler
//!   and Infisical. The user's own come first: switched on, named by something they allowed, or
//!   with its program on this computer. The rest are under "More password managers", closed until
//!   it's opened. Each has a sheet that sets it up.
//! - **Saved in Trek**: the keys the user gave Trek for their agents (`keychain://NAME`), one row
//!   each.
//! - **Website passwords** and **Passkeys**: the Browser's own (macOS, `passwords.rs`).
//! - **Activity**: the audit log and the grants.
//!
//! Agents name a secret by reference and Trek fetches it after the user's yes on the thread's
//! card; they never see a value. Tokens typed here go to the build-tied Keychain and nowhere
//! else; Bitwarden's master password goes to `bw unlock` and its session key stays in Trek's
//! memory until it quits. Apple's Passwords app has no way in for other apps, so it has no row.

use super::connections::Tone;
use super::{Probe, SettingsView};
use crate::icons::Mark;
use crate::scale::{radius, text};
use crate::time::in_a_sentence;
use crate::ui::KeyboardReachable as _;
use crate::workspace::{Route, SettingsSection, Workspace, WorkspaceEvent};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, IconName, Sizable as _, StyledExt as _,
    WindowExt as _, h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use trek_core::secrets::doppler::{self, Doppler};
use trek_core::secrets::grants::Grant;
use trek_core::secrets::infisical::{self, Infisical};
use trek_core::secrets::providers::{self, Bitwarden, BitwardenSecrets, OnePassword};
use trek_core::secrets::{Provider, audit, bws};
use trek_i18n::{Said, said, t};
use zeroize::Zeroizing;

/// Where each provider's CLI is explained and downloaded (its own docs).
pub(crate) fn install_page(provider: Provider) -> &'static str {
    match provider {
        Provider::Trek => "",
        Provider::OnePassword => "https://developer.1password.com/docs/cli/get-started/",
        Provider::Bitwarden => "https://bitwarden.com/help/cli/",
        Provider::BitwardenSecrets => "https://bitwarden.com/help/secrets-manager-cli/",
        Provider::Doppler => "https://docs.doppler.com/docs/cli",
        Provider::Infisical => "https://infisical.com/docs/cli/overview",
        Provider::Vault => "",
    }
}

/// What tells `provider` apart in a list, where its name alone doesn't: Bitwarden makes two.
pub(crate) fn line(provider: Provider) -> String {
    match provider {
        Provider::BitwardenSecrets => t!("managers-line-bitwarden-secrets"),
        _ => String::new(),
    }
}

/// What agents do with each, as its sheet says.
pub(crate) fn about(provider: Provider) -> String {
    match provider {
        Provider::Trek => t!("managers-about-trek"),
        Provider::OnePassword => t!("managers-about-1password"),
        Provider::Bitwarden => t!("managers-about-bitwarden"),
        Provider::BitwardenSecrets => t!("managers-about-bitwarden-secrets"),
        Provider::Doppler => t!("managers-about-doppler"),
        Provider::Infisical => t!("managers-about-infisical"),
        // Website passwords has these; no row here.
        Provider::Vault => t!("managers-about-vault"),
    }
}

/// What the rows read off the main thread.
#[derive(Debug, Clone)]
pub(crate) struct ManagersProbe {
    pub one_password: OnePassword,
    pub bitwarden: Bitwarden,
    pub bitwarden_secrets: BitwardenSecrets,
    pub doppler: Doppler,
    pub infisical: Infisical,
    /// The CLIs Trek can install itself here (`providers::installer`), and with what.
    pub installers: Vec<(Provider, providers::Installer)>,
    /// Each of Trek's own secrets: whether this build can read it (`None`: another build saved it).
    pub keychain: Vec<(String, Option<bool>)>,
}

impl ManagersProbe {
    fn read(names: Vec<String>) -> Self {
        // Each one runs its own CLI: side by side, so one that's slow holds up none.
        let (one_password, bitwarden, bitwarden_secrets, doppler, infisical) =
            std::thread::scope(|s| {
                let op = s.spawn(providers::one_password);
                let bw = s.spawn(providers::bitwarden);
                let bws = s.spawn(providers::bitwarden_secrets);
                let doppler = s.spawn(doppler::status);
                let infisical = infisical::status();
                (
                    op.join().unwrap_or(OnePassword::NotInstalled),
                    bw.join().unwrap_or(Bitwarden::NotInstalled),
                    bws.join().unwrap_or(BitwardenSecrets::NotInstalled),
                    doppler.join().unwrap_or(Doppler::NotInstalled),
                    infisical,
                )
            });
        ManagersProbe {
            one_password,
            bitwarden,
            bitwarden_secrets,
            doppler,
            infisical,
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
    /// The managers whose program (the CLI Trek runs, not a desktop app) is on this computer.
    /// Nothing is run to find out, and it's looked for as soon as Settings opens, so the rows'
    /// order is known before the page is, and long before `probe` says how each stands.
    found: Probe<Vec<Provider>>,
    /// The rows above "More password managers", settled once a visit to the page: one that's set
    /// up or installed meanwhile stays where it is.
    listed: Option<Vec<Provider>>,
    /// "More password managers" is open.
    more_open: bool,
    /// Managers a search or a link asked for: the fold opens if one of them is in it.
    asked: Vec<Provider>,
    /// Something being saved, removed, unlocked or checked.
    busy: bool,
    /// Why the last step didn't go through, for the sheet.
    pub(crate) error: Option<Said>,
    /// A CLI being installed (`providers::install`).
    pub(crate) installing: Option<Provider>,
    /// Why the last install didn't go, for its row and sheet.
    pub(crate) install_failed: Option<(Provider, Said)>,
    /// A login the sheet started in the terminal, until it ends.
    login: Option<Login>,
}

/// Bitwarden's own login, run in Trek's terminal.
const BITWARDEN_LOGIN: &str = "bw login";

/// `BITWARDEN_LOGIN` under way: the screen it left Settings for, once that's shown.
#[derive(Default)]
struct Login {
    beside: Option<Route>,
}

impl ManagersRow {
    /// The app shows `route`: the first one outside Settings is where a login's terminal is.
    pub(super) fn went_to(&mut self, route: &Route) {
        if let Some(login) = &mut self.login
            && login.beside.is_none()
            && !matches!(route, Route::Settings(_))
        {
            login.beside = Some(route.clone());
        }
    }

    /// Leaving the page: the next visit looks at the computer again, with the fold closed.
    pub(super) fn leave(&mut self) {
        self.probe.invalidate();
        self.found.invalidate();
        self.listed = None;
        self.more_open = false;
        // An install left running is shown on the way back, however it went.
        self.asked = self.installing.into_iter().collect();
    }

    /// Whether the rows' order is settled: until then, what's below them may move.
    pub(super) fn settled(&self) -> bool {
        self.listed.is_some()
    }

    /// What's installed may have changed: look again before the page is next opened.
    pub(super) fn look_again(&mut self) {
        self.found.invalidate();
    }

    /// `providers` are on their way to the page: it shows them, in the fold or out of it.
    pub(super) fn ask_for(&mut self, providers: impl IntoIterator<Item = Provider>) {
        self.asked.extend(providers);
    }
}

/// The managers there are to list, in their order (not Trek's own store, which has a section).
fn managers() -> impl Iterator<Item = Provider> {
    Provider::ALL.into_iter().filter(|p| *p != Provider::Trek)
}

/// The rows above "More password managers": those `known` as the user's before the computer is
/// looked at, then those `found` on it, so nothing that's already drawn moves. With neither, the
/// ones a person keeps their own passwords in.
fn yours(known: &[Provider], found: &[Provider]) -> Vec<Provider> {
    let mut mine = known.to_vec();
    mine.extend(managers().filter(|p| found.contains(p) && !known.contains(p)));
    if mine.is_empty() {
        mine.extend(managers().filter(|p| p.personal()));
    }
    mine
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
            Provider::Doppler => self.doppler != Doppler::NotInstalled,
            Provider::Infisical => self.infisical != Infisical::NotInstalled,
            Provider::Vault => true,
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
        return (Tone::Quiet, t!("connections-checking"), None);
    };
    let off = |what: String| (Tone::Quiet, t!("settings-off"), Some(what));
    match provider {
        // A row for each key instead (`key_row`).
        Provider::Trek => (Tone::Quiet, String::new(), None),
        Provider::OnePassword => match &p.one_password {
            OnePassword::NotInstalled => (
                Tone::Quiet,
                t!("connections-not-installed"),
                Some(t!("managers-1password-cli")),
            ),
            OnePassword::TokenLocked => (
                Tone::NeedsYou,
                t!("managers-allow-access"),
                Some(t!("managers-1password-locked")),
            ),
            OnePassword::ServiceAccount(Err(why)) => (
                Tone::Bad,
                t!("managers-1password-refused"),
                Some(why.shown().into_owned()),
            ),
            OnePassword::ServiceAccount(Ok(url)) if !on => {
                off(t!("managers-1password-account", url = url.shown()))
            }
            OnePassword::ServiceAccount(Ok(url)) => (
                Tone::Good,
                t!("connections-connected"),
                Some(t!("managers-1password-account", url = url.shown())),
            ),
            OnePassword::DesktopApp(accounts) if accounts.is_empty() => (
                Tone::NeedsYou,
                t!("managers-1password-integration"),
                Some(t!("managers-1password-integration-how")),
            ),
            OnePassword::DesktopApp(accounts) if !on => off(listed(accounts)),
            OnePassword::DesktopApp(accounts) => (
                Tone::Good,
                t!("connections-connected"),
                Some(listed(accounts)),
            ),
        },
        Provider::Bitwarden => match &p.bitwarden {
            Bitwarden::NotInstalled => (
                Tone::Quiet,
                t!("connections-not-installed"),
                Some(t!("managers-bitwarden-cli")),
            ),
            Bitwarden::LoggedOut => (
                Tone::NeedsYou,
                t!("managers-log-in"),
                Some(t!("managers-bitwarden-log-in-how")),
            ),
            Bitwarden::Locked(email) => (
                Tone::NeedsYou,
                t!("managers-locked"),
                Some(t!("managers-bitwarden-locked", email = email)),
            ),
            Bitwarden::Unlocked(email) if !on => {
                off(t!("managers-bitwarden-unlocked", email = email))
            }
            Bitwarden::Unlocked(email) => (
                Tone::Good,
                t!("managers-unlocked"),
                Some(t!("managers-bitwarden-until", email = email)),
            ),
            Bitwarden::Problem(why) => (
                Tone::Bad,
                t!("managers-bitwarden-unreadable"),
                Some(why.shown().into_owned()),
            ),
        },
        Provider::BitwardenSecrets => match &p.bitwarden_secrets {
            BitwardenSecrets::NotInstalled => (
                Tone::Quiet,
                t!("connections-not-installed"),
                Some(t!("managers-bws-cli")),
            ),
            BitwardenSecrets::NoToken => (
                Tone::NeedsYou,
                t!("managers-bws-needs-token"),
                Some(t!("managers-bws-needs-token-how")),
            ),
            BitwardenSecrets::TokenLocked => (
                Tone::NeedsYou,
                t!("managers-allow-access"),
                Some(t!("managers-bws-locked")),
            ),
            BitwardenSecrets::Token(Err(why)) => (
                Tone::Bad,
                t!("managers-token-refused"),
                Some(why.shown().into_owned()),
            ),
            BitwardenSecrets::Token(Ok((n, server))) => {
                let mut projects = t!("managers-projects", count = *n);
                if let Some(s) = server {
                    projects.push_str(&format!(" · {}", host_of(s)));
                }
                if on {
                    (Tone::Good, t!("connections-connected"), Some(projects))
                } else {
                    off(projects)
                }
            }
        },
        Provider::Doppler => match &p.doppler {
            Doppler::NotInstalled => (
                Tone::Quiet,
                t!("connections-not-installed"),
                Some(t!("managers-doppler-cli")),
            ),
            Doppler::NoToken => (
                Tone::NeedsYou,
                t!("managers-doppler-needs-token"),
                Some(t!("managers-doppler-needs-token-how")),
            ),
            Doppler::TokenLocked => (
                Tone::NeedsYou,
                t!("managers-allow-access"),
                Some(t!("managers-doppler-locked")),
            ),
            Doppler::Tokens(all) => {
                if let Some((config, Err(why))) = all.iter().find(|(_, r)| r.is_err()) {
                    return (
                        Tone::Bad,
                        t!("managers-token-refused"),
                        Some(format!("{}: {}", config.shown(), why.shown())),
                    );
                }
                let names = listed(all.iter().map(|(c, _)| c));
                if on {
                    (Tone::Good, t!("connections-connected"), Some(names))
                } else {
                    off(names)
                }
            }
        },
        Provider::Infisical => match &p.infisical {
            Infisical::NotInstalled => (
                Tone::Quiet,
                t!("connections-not-installed"),
                Some(t!("managers-infisical-cli")),
            ),
            Infisical::NoIdentity => (
                Tone::NeedsYou,
                t!("managers-infisical-needs-identity"),
                Some(t!("managers-infisical-needs-identity-how")),
            ),
            Infisical::IdentityLocked => (
                Tone::NeedsYou,
                t!("managers-allow-access"),
                Some(t!("managers-infisical-locked")),
            ),
            Infisical::Identity(_, Err(why)) => (
                Tone::Bad,
                t!("managers-infisical-refused"),
                Some(why.shown().into_owned()),
            ),
            Infisical::Identity(server, Ok(())) => {
                let server = host_of(server).to_string();
                if on {
                    (Tone::Good, t!("connections-connected"), Some(server))
                } else {
                    off(server)
                }
            }
        },
        // No row: the Browser's own passwords are under Website passwords.
        Provider::Vault => (Tone::Quiet, String::new(), None),
    }
}

/// Several accounts' names on one line.
fn listed<'a>(names: impl IntoIterator<Item = &'a Said>) -> String {
    let names: Vec<_> = names.into_iter().map(Said::shown).collect();
    names.join(", ")
}

/// A server's address without its scheme, as a row shows it.
fn host_of(server: &str) -> &str {
    server.split_once("://").map_or(server, |(_, h)| h)
}

/// Which of a service's servers the user is on: its US cloud, its EU one, or their own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Region {
    #[default]
    Us,
    Eu,
    Own,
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
        Provider::Doppler => {
            matches!(&p.doppler, Doppler::Tokens(t) if t.iter().any(|(_, r)| r.is_ok()))
        }
        Provider::Infisical => matches!(p.infisical, Infisical::Identity(_, Ok(()))),
        Provider::Vault => false,
    }
}

/// The brand of `provider`, as its releases are named.
fn brand(provider: Provider) -> &'static str {
    match provider {
        Provider::BitwardenSecrets => Provider::Bitwarden.name(),
        p => p.name(),
    }
}

/// What installs a CLI, as a terminal is told.
fn command(how: &providers::Installer) -> String {
    format!("{} {}", how.program, how.args.join(" "))
}

/// What a key's row says: where agents may use it without asking, and when one last did.
fn about_key(name: &str, grants: &[Grant], events: Option<&[audit::Event]>) -> String {
    let reference = format!("keychain://{name}");
    // A bot's grant is that bot's alone, in no project.
    let given = |bot: bool| {
        let whose = |g: &Grant| match bot {
            true => g.bot.clone(),
            false => g.bot.is_none().then(|| g.project.clone()),
        };
        grants
            .iter()
            .filter(|g| g.pattern == reference)
            .filter_map(whose)
            .collect::<std::collections::BTreeSet<_>>()
            .len()
    };
    let allowed = match (given(false), given(true)) {
        (0, 0) => t!("managers-key-asks"),
        (projects, 0) => t!("managers-key-projects", projects = projects),
        (0, bots) => t!("managers-key-bots", bots = bots),
        (projects, bots) => t!(
            "managers-key-projects-bots",
            projects = projects,
            bots = bots
        ),
    };
    // Still being read: when it was last used isn't known yet.
    let Some(events) = events else {
        return allowed;
    };
    let used = events
        .iter()
        .filter(|e| e.kind == Some(audit::Kind::Used) && e.references.contains(&reference))
        .map(|e| e.at)
        .max();
    match used {
        Some(at) => t!(
            "managers-key-used",
            allowed = allowed,
            when = in_a_sentence(at)
        ),
        None => t!("managers-key-unused", allowed = allowed),
    }
}

/// A provider's mark: its logo tile, or a key for Trek's own store.
fn mark(provider: Provider, cx: &App) -> AnyElement {
    match provider {
        Provider::Trek | Provider::Vault => SettingsView::icon_mark(Mark::Passwords, cx),
        p => SettingsView::picture_mark(logo_file(p), cx),
    }
}

/// Its logo's file.
pub(crate) fn logo_file(provider: Provider) -> &'static str {
    match provider {
        Provider::Trek | Provider::Vault => "",
        Provider::OnePassword => "integrations/1password.svg",
        Provider::Bitwarden | Provider::BitwardenSecrets => "integrations/bitwarden.svg",
        Provider::Doppler => "integrations/doppler.svg",
        Provider::Infisical => "integrations/infisical.svg",
    }
}

fn set_on(provider: Provider) -> fn(&mut trek_core::settings::Settings, bool) {
    match provider {
        Provider::Trek | Provider::Vault => |_, _| {},
        Provider::OnePassword => |s, v| s.secrets.one_password = v,
        Provider::Bitwarden => |s, v| s.secrets.bitwarden = v,
        Provider::BitwardenSecrets => |s, v| s.secrets.bitwarden_secrets = v,
        Provider::Doppler => |s, v| s.secrets.doppler = v,
        Provider::Infisical => |s, v| s.secrets.infisical = v,
    }
}

fn switch_id(provider: Provider) -> &'static str {
    match provider {
        Provider::Trek => "secrets-keychain-switch",
        Provider::OnePassword => "secrets-1password-switch",
        Provider::Bitwarden => "secrets-bitwarden-switch",
        Provider::BitwardenSecrets => "secrets-bitwarden-secrets-switch",
        Provider::Doppler => "secrets-doppler-switch",
        Provider::Infisical => "secrets-infisical-switch",
        Provider::Vault => "secrets-vault-switch",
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
        work: impl FnOnce() -> Result<(), Said> + Send + 'static,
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
                .unwrap_or_else(|_| Err(said!("connections-stopped")));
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
                .unwrap_or_else(|_| Err(said!("connections-stopped")));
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

    /// `bw login` in Trek's terminal, which Settings and its sheet make way for; the sheet comes
    /// back once it's done (`manager_login_ended`).
    fn log_in_to_bitwarden(&mut self, cx: &mut Context<Self>) {
        self.managers.login = Some(Login::default());
        self.workspace.update(cx, |_, cx| {
            cx.emit(WorkspaceEvent::RunInTerminal {
                command: BITWARDEN_LOGIN.into(),
                cwd: None,
            })
        });
    }

    /// A command of Trek's ended in a terminal. When it was the login the sheet started, and it
    /// took, the sheet opens again at its next step. One that didn't take leaves the terminal
    /// there, which says why, and someone who has gone elsewhere since is left where they are.
    pub(super) fn manager_login_ended(
        &mut self,
        command: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if command != BITWARDEN_LOGIN || self.managers.login.is_none() {
            return;
        }
        let (tx, rx) = async_channel::bounded(1);
        trek_core::runtime().spawn_blocking(move || {
            let _ = tx.send_blocking(providers::bitwarden());
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Bitwarden::Locked(_) | Bitwarden::Unlocked(_)) = rx.recv().await else {
                return;
            };
            let _ = this.update_in(cx, |this, window, cx| {
                // Only now: one that ended without logging in may have another behind it.
                let Some(login) = this.managers.login.take() else {
                    return;
                };
                let ws = this.workspace.read(cx);
                if ws.ide()
                    || login.beside.as_ref() != Some(&ws.route)
                    || window.has_active_dialog(cx)
                {
                    return;
                }
                this.workspace.update(cx, |ws, cx| {
                    ws.open_settings(SettingsSection::PasswordManagers, cx)
                });
                this.open_manager_sheet(Provider::Bitwarden, window, cx);
            });
        })
        .detach();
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
                t!("connections-installing"),
                installer.map(|i| match i.download {
                    Some(_) => t!("managers-from-releases", brand = brand(provider)),
                    None => t!("managers-with", installer = i.name),
                }),
            ),
            (Some((p, why)), _) if *p == provider && !installed => (
                Tone::Bad,
                t!("connections-install-failed"),
                Some(why.shown().into_owned()),
            ),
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
                        .label(t!("connections-install"))
                        .tooltip(match how.download {
                            Some((version, _)) => t!(
                                "managers-tip-download",
                                version = version,
                                brand = brand(provider)
                            ),
                            None => t!(
                                "managers-tip-install",
                                installer = how.name,
                                command = command(&how)
                            ),
                        })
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
                        .label(t!("managers-get-cli"))
                        .on_click(move |_, _, cx| cx.open_url(install_page(provider))),
                ),
            })
            .child(
                Button::new(SharedString::from(format!("secrets-{key}-setup")))
                    .small()
                    // The row's next step, until it's connected.
                    .map(|b| if ready { b.ghost() } else { b.outline() })
                    .label(match probe.as_ref().map(|p| &p.bitwarden) {
                        _ if ready => t!("connections-details"),
                        Some(Bitwarden::Locked(_)) if provider == Provider::Bitwarden => {
                            t!("managers-unlock-more")
                        }
                        _ => t!("connections-set-up"),
                    })
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open_manager_sheet(provider, window, cx)
                    })),
            )
            .when(ready, |el| {
                el.child(
                    div()
                        .pl_1()
                        .child(self.switch(switch_id(provider), on, set_on(provider))),
                )
            });
        let row = Self::integration(
            mark(provider, cx),
            provider.name(),
            line(provider),
            Self::status_line(
                SharedString::from(format!("secrets-{key}-status")),
                tone,
                words,
                detail,
                cx,
            ),
            controls,
            cx,
        );
        // Named, so its buttons ("Set up", "Install") are heard as this manager's.
        div()
            .id(SharedString::from(format!("secrets-{key}-row")))
            .test_support()
            .role(Role::Group)
            .aria_label(provider.name())
            .child(row)
            .into_any_element()
    }

    /// Settings › Passwords & Keys.
    pub(super) fn passwords_page(
        &mut self,
        s: &trek_core::settings::Settings,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        self.probe_password_managers(cx);
        let mut out = self.managers_section(cx);
        out.extend(self.saved_in_trek_section(cx));
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        out.extend(self.website_passwords_section(s, cx));
        #[cfg(target_os = "macos")]
        out.extend(self.passkeys_section(cx));
        #[cfg(not(any(target_os = "macos", target_os = "linux")))]
        let _ = s;
        out.extend(self.secrets_activity_section(cx));
        out
    }

    /// Look for the managers' programs, unless that's fresh or under way.
    pub(super) fn look_for_managers(&mut self, cx: &mut Context<Self>) {
        self.probe(
            |this| &mut this.managers.found,
            || {
                managers()
                    .filter(|p| providers::program(*p).is_some())
                    .collect()
            },
            cx,
        );
    }

    /// The managers known as the user's without looking at the computer: agents may use them, or
    /// something the user allowed names one.
    fn managers_known(&self, cx: &App) -> Vec<Provider> {
        let ws = self.workspace.read(cx);
        let grants = ws.secret_grants(None);
        managers()
            .filter(|p| {
                ws.settings.secrets.on(*p)
                    || grants
                        .iter()
                        .any(|g| Provider::named_in(&g.pattern) == Some(*p))
            })
            .collect()
    }

    /// Your password manager: the user's own, a row each, then the others in a fold.
    fn managers_section(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        if self.managers.listed.is_none() {
            self.look_for_managers(cx);
            let found = &self.managers.found;
            if let Some(found) = found.value.as_ref().filter(|_| found.fresh) {
                self.managers.listed = Some(yours(&self.managers_known(cx), found));
            }
        }
        let rows = match self.managers.listed.clone() {
            Some(mine) => {
                let others: Vec<Provider> = managers().filter(|p| !mine.contains(p)).collect();
                let asked = std::mem::take(&mut self.managers.asked);
                self.managers.more_open |= asked.iter().any(|p| others.contains(p));
                let mut rows: Vec<AnyElement> =
                    mine.iter().map(|p| self.manager_row(*p, cx)).collect();
                if !others.is_empty() {
                    rows.push(self.more_managers_row(&others, cx));
                    if self.managers.more_open {
                        rows.extend(others.iter().map(|p| self.manager_row(*p, cx)));
                    }
                }
                rows
            }
            // A moment: what's known already has its place, and the rest comes below it.
            None => {
                let known = self.managers_known(cx);
                let mut rows: Vec<AnyElement> =
                    known.iter().map(|p| self.manager_row(*p, cx)).collect();
                rows.push(Self::plain_row(
                    "secrets-looking",
                    Self::icon_mark(Mark::Passwords, cx),
                    t!("connections-checking"),
                    "",
                    div(),
                    cx,
                ));
                rows
            }
        };
        vec![
            self.first_section(
                Some(SettingsSection::PasswordManagers),
                &t!("managers-title"),
                &t!("managers-note"),
                cx,
            ),
            crate::ui::group(rows, cx),
        ]
    }

    /// "More password managers": the fold's own row, which opens and closes it. It names what's
    /// in it.
    fn more_managers_row(&self, others: &[Provider], cx: &mut Context<Self>) -> AnyElement {
        let open = self.managers.more_open;
        let title = t!("managers-more");
        let names: Vec<&str> = others.iter().map(|p| p.name()).collect();
        let names = names.join(", ");
        let label = format!("{title}: {names}");
        let theme = cx.theme();
        let (hover, muted) = (theme.foreground.opacity(0.04), theme.muted_foreground);
        let row = Self::plain_row(
            "secrets-more-row",
            Self::icon_mark(IconName::Ellipsis, cx),
            title,
            names,
            Icon::new(if open {
                IconName::ChevronDown
            } else {
                IconName::ChevronRight
            })
            .size(px(16.))
            .text_color(muted),
            cx,
        );
        div()
            .id("secrets-more-managers")
            .keyboard_reachable(cx)
            .role(Role::Button)
            .aria_label(label)
            .aria_expanded(open)
            // Its highlight reaches past the column; its words stay on the rows' line.
            .mx(px(-8.))
            .px(px(8.))
            .rounded(px(crate::fluent::control(radius::CONTROL)))
            .cursor_pointer()
            .hover(move |s| s.bg(hover))
            .on_click(cx.listener(|this, _, _, cx| {
                this.managers.more_open = !this.managers.more_open;
                // One of them may have been installed outside Trek since the page was read.
                if this.managers.more_open {
                    this.managers.probe.invalidate();
                    this.probe_password_managers(cx);
                }
                cx.notify();
            }))
            .child(row)
            .test_support()
            .into_any_element()
    }

    /// Saved in Trek: a row for each key, and one for adding another.
    fn saved_in_trek_section(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let names = self.workspace.read(cx).settings.secrets.keychain.clone();
        // Read in the background and kept: a key's row says when it was last used once it's here.
        let log = (!names.is_empty())
            .then(|| self.workspace.update(cx, |ws, cx| ws.activity(cx)))
            .flatten();
        let events = log.as_ref().map(|log| log.0.as_slice());
        let mut rows: Vec<AnyElement> = names
            .into_iter()
            .enumerate()
            .map(|(i, name)| self.key_row(i, name, events, cx))
            .collect();
        rows.push(Self::plain_row(
            "secrets-key-add-row",
            Self::icon_mark(IconName::Plus, cx),
            t!("managers-key-add"),
            if cfg!(target_os = "linux") {
                t!("managers-key-place-keyring")
            } else {
                t!("managers-key-add-note")
            },
            Button::new("secrets-keychain-setup")
                .small()
                .outline()
                .label(t!("managers-add-more"))
                .on_click(cx.listener(|this, _, window, cx| {
                    this.open_manager_sheet(Provider::Trek, window, cx)
                })),
            cx,
        ));
        vec![
            self.section(None, &t!("managers-keys"), &t!("managers-keys-note"), cx),
            crate::ui::group(rows, cx),
        ]
    }

    /// One key saved in Trek: where agents may use it without asking, and when one last did.
    fn key_row(
        &self,
        i: usize,
        name: String,
        events: Option<&[audit::Event]>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let has = self
            .managers
            .probe
            .value
            .as_ref()
            .and_then(|p| p.keychain.iter().find(|(n, _)| *n == name))
            .map(|(_, has)| *has);
        let grants = self.workspace.read(cx).secret_grants(None);
        let about = match has {
            Some(Some(false)) => t!("managers-key-missing"),
            Some(None) => t!("managers-key-locked"),
            _ => about_key(&name, &grants, events),
        };
        let (again, gone) = (name.clone(), name.clone());
        Self::plain_row(
            ("secrets-key-row", i),
            Self::icon_mark(Mark::Passwords, cx),
            name,
            about,
            h_flex()
                .gap_1()
                .child(
                    Button::new(("secrets-keychain-replace", i))
                        .small()
                        .ghost()
                        .label(t!("managers-key-replace"))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.open_key_sheet(Some(again.clone()), window, cx)
                        })),
                )
                .child(
                    Button::new(("secrets-keychain-remove", i))
                        .small()
                        .ghost()
                        .destructive()
                        .label(t!("settings-remove"))
                        .on_click(cx.listener(move |_, _, window, cx| {
                            confirm_remove_key(cx.entity().downgrade(), gone.clone(), window, cx)
                        })),
                ),
            cx,
        )
    }

    /// Activity: every time a secret was asked for, and what the user has allowed.
    fn secrets_activity_section(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let row = Self::plain_row(
            "secrets-activity-row",
            Self::icon_mark(crate::assets::Lucide::RotateCcwClock, cx),
            t!("managers-activity-who"),
            t!("managers-activity-note"),
            Button::new("secrets-activity")
                .small()
                .outline()
                .label(t!("palette-open"))
                .on_click(
                    cx.listener(|this, _, window, cx| this.open_secrets_activity(window, cx)),
                ),
            cx,
        );
        vec![
            self.section(None, &t!("managers-activity"), "", cx),
            crate::ui::group(vec![row], cx),
        ]
    }

    /// The sheet that saves a key in Trek: a new one, or another value for `name`.
    pub(crate) fn open_key_sheet(
        &mut self,
        name: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.managers.error = None;
        let view = cx.entity();
        let title = match &name {
            Some(name) => t!("managers-key-replace-title", name = name),
            None => t!("managers-key-add"),
        };
        let sheet = cx.new(|cx| KeySheet::new(name, view, window, cx));
        window.open_dialog(cx, move |dialog, _, cx| {
            dialog
                .title(title.clone())
                .w(px(480.))
                .child(sheet.clone())
                .footer(sheet.update(cx, |sheet, cx| sheet.footer(cx)))
        });
    }

    /// The sheet that sets `provider` up.
    pub(crate) fn open_manager_sheet(
        &mut self,
        provider: Provider,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if provider == Provider::Trek {
            return self.open_key_sheet(None, window, cx);
        }
        self.managers.ask_for([provider]);
        self.managers.probe.invalidate();
        self.managers.error = None;
        self.probe_password_managers(cx);
        cx.notify();
        let view = cx.entity();
        let workspace = self.workspace.clone();
        let sheet = cx.new(|cx| ManagerSheet::new(provider, view, workspace, window, cx));
        let title = t!("managers-connect-title", name = provider.name());
        window.open_dialog(cx, move |dialog, _, _| {
            let footer = gpui_kit::component::dialog::DialogFooter::new()
                .gap_2()
                .child(
                    Button::new("secrets-sheet-docs")
                        .small()
                        .ghost()
                        .label(t!("managers-docs"))
                        .on_click(move |_, _, cx| cx.open_url(install_page(provider))),
                );
            dialog
                .title(title.clone())
                .w(px(600.))
                .child(sheet.clone())
                .footer(
                    footer.child(
                        Button::new("secrets-sheet-done")
                            .small()
                            .primary()
                            .label(t!("usage-picked"))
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
                .title(t!("managers-activity-who"))
                .w(px(680.))
                .child(sheet.clone())
                .footer(
                    gpui_kit::component::dialog::DialogFooter::new()
                        .gap_2()
                        .child(
                            Button::new("secrets-activity-export")
                                .small()
                                .ghost()
                                .label(t!("managers-activity-export"))
                                .on_click(move |_, _, cx| csv.update(cx, |s, cx| s.export(cx))),
                        )
                        .child(
                            Button::new("secrets-activity-done")
                                .small()
                                .primary()
                                .label(t!("usage-picked"))
                                .on_click(|_, window, cx| window.close_dialog(cx)),
                        ),
                )
        });
    }
}

/// Ask before a key saved in Trek goes: nothing brings its value back.
fn confirm_remove_key(
    view: WeakEntity<SettingsView>,
    name: String,
    window: &mut Window,
    cx: &mut App,
) {
    use gpui_kit::component::dialog::{DialogAction, DialogClose, DialogFooter};
    window.open_alert_dialog(cx, move |alert, _, _| {
        let (view, name) = (view.clone(), name.clone());
        alert
            .title(t!("managers-key-remove-title", name = &name))
            .description(t!("managers-key-remove-note"))
            .footer(
                DialogFooter::new()
                    .child(
                        DialogClose::new().child(
                            Button::new("secrets-keychain-remove-cancel")
                                .small()
                                .ghost()
                                .label(t!("connections-cancel")),
                        ),
                    )
                    .child(
                        DialogAction::new().child(
                            Button::new("secrets-keychain-remove-ok")
                                .small()
                                .with_variant(gpui_kit::component::button::ButtonVariant::Danger)
                                .label(t!("settings-remove"))
                                .on_click(move |_, _, cx| {
                                    let (gone, listed) = (name.clone(), name.clone());
                                    let _ = view.update(cx, |this, cx| {
                                        this.managers_do(
                                            move || {
                                                providers::keychain_remove(&gone);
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
                                }),
                        ),
                    ),
            )
    });
}

/// The form that saves a key in Trek: its name (fixed when it's a new value for one) and value.
struct KeySheet {
    settings: Entity<SettingsView>,
    /// The key being given another value.
    replacing: Option<String>,
    name: Entity<InputState>,
    value: Entity<InputState>,
    /// Its save is under way: the sheet closes itself once it's in.
    saving: bool,
    _subs: Vec<Subscription>,
}

impl KeySheet {
    fn new(
        replacing: Option<String>,
        settings: Entity<SettingsView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let name = cx.new(|cx| InputState::new(window, cx).placeholder("GITHUB_TOKEN"));
        let value = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(t!("managers-key-paste"))
                .masked(true)
        });
        let first = if replacing.is_some() { &value } else { &name };
        first.update(cx, |s, cx| s.focus(window, cx));
        let subs = vec![
            cx.observe_in(&settings, window, |this, settings, window, cx| {
                let managers = &settings.read(cx).managers;
                if this.saving && !managers.busy {
                    this.saving = false;
                    if managers.error.is_none() {
                        window.close_dialog(cx);
                    }
                }
                cx.notify();
            }),
            cx.subscribe_in(&name, window, |this, _, e: &InputEvent, window, cx| {
                this.typed(e, window, cx)
            }),
            cx.subscribe_in(&value, window, |this, _, e: &InputEvent, window, cx| {
                this.typed(e, window, cx)
            }),
        ];
        Self {
            settings,
            replacing,
            name,
            value,
            saving: false,
            _subs: subs,
        }
    }

    fn typed(&mut self, e: &InputEvent, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(e, InputEvent::PressEnter { .. }) && self.can_save(cx) {
            self.save(window, cx);
        }
        cx.notify();
    }

    fn name(&self, cx: &App) -> String {
        match &self.replacing {
            Some(name) => name.clone(),
            None => self.name.read(cx).value().trim().to_string(),
        }
    }

    fn can_save(&self, cx: &App) -> bool {
        !self.saving
            && trek_core::session_secrets::valid_name(&self.name(cx))
            && !self.value.read(cx).value().is_empty()
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.name(cx);
        let value = Zeroizing::new(self.value.read(cx).value().to_string());
        // The typed value leaves the field at once, whatever happens next.
        self.value.update(cx, |s, cx| s.set_value("", window, cx));
        self.saving = true;
        let saved = name.clone();
        self.settings.update(cx, |s, cx| {
            s.managers_do(
                move || providers::keychain_save(&name, &value).map_err(|e| Said::of(&*e)),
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

    fn footer(&mut self, cx: &mut Context<Self>) -> gpui_kit::component::dialog::DialogFooter {
        gpui_kit::component::dialog::DialogFooter::new()
            .gap_2()
            .child(
                Button::new("secrets-sheet-cancel")
                    .small()
                    .ghost()
                    .label(t!("connections-cancel"))
                    .on_click(|_, window, cx| window.close_dialog(cx)),
            )
            .child(
                Button::new("secrets-sheet-save")
                    .small()
                    .primary()
                    .label(t!("connections-save"))
                    .loading(self.saving)
                    .disabled(!self.can_save(cx))
                    .on_click(cx.listener(|this, _, window, cx| this.save(window, cx))),
            )
    }
}

impl Render for KeySheet {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let name = self.name(cx);
        let error = self.settings.read(cx).managers.error.as_ref();
        let error = error.map(|e| e.shown().into_owned());
        let field = |label: String, input: AnyElement| {
            v_flex()
                .gap(px(6.))
                .child(div().text_size(px(text::BODY)).font_medium().child(label))
                .child(input)
        };
        // What an agent would ask for, or why a name won't do.
        let hint = if name.is_empty() {
            t!("managers-key-name-empty")
        } else if trek_core::session_secrets::valid_name(&name) {
            t!("managers-key-name-good", name = name)
        } else {
            t!("managers-key-name-bad")
        };
        #[cfg(any(test, feature = "test-support"))]
        super::shown::text(&hint);
        v_flex()
            .id("secrets-sheet")
            .test_support()
            .gap(px(12.))
            .when(self.replacing.is_none(), |el| {
                el.child(field(
                    t!("managers-key-name"),
                    Input::new(&self.name)
                        .id("secrets-keychain-name")
                        .into_any_element(),
                ))
            })
            .child(field(
                t!("managers-key-value"),
                Input::new(&self.value)
                    .id("secrets-keychain-value")
                    .mask_toggle()
                    .into_any_element(),
            ))
            .child(
                div()
                    .text_size(px(text::LABEL))
                    .line_height(relative(1.5))
                    .text_color(theme.muted_foreground)
                    .child(hint),
            )
            .children(error.map(|why| {
                #[cfg(any(test, feature = "test-support"))]
                super::shown::text(&why);
                div()
                    .id("secrets-sheet-error")
                    .text_size(px(text::LABEL))
                    .text_color(crate::palette::red(cx))
                    .child(why)
            }))
    }
}

/// The sheet for one provider: its steps, each checked once done.
pub(crate) struct ManagerSheet {
    provider: Provider,
    settings: Entity<SettingsView>,
    workspace: Entity<Workspace>,
    /// A token or master password (masked), or Infisical's client ID.
    first: Entity<InputState>,
    /// Infisical's client secret, masked.
    second: Entity<InputState>,
    /// Which of the service's servers, for the two that have a choice.
    region: Region,
    /// The address of the user's own server.
    server: Entity<InputState>,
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
            Provider::OnePassword => t!("managers-field-1password"),
            Provider::Bitwarden => t!("managers-field-bitwarden"),
            Provider::BitwardenSecrets => t!("managers-bws-token"),
            Provider::Doppler => t!("managers-field-doppler"),
            Provider::Infisical => t!("managers-field-client-id"),
            Provider::Trek | Provider::Vault => String::new(),
        };
        let first = cx.new(|cx| {
            let s = InputState::new(window, cx).placeholder(placeholder);
            if provider == Provider::Infisical {
                s
            } else {
                s.masked(true)
            }
        });
        let second = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(t!("managers-field-client-secret"))
                .masked(true)
        });
        let server = cx.new(|cx| {
            InputState::new(window, cx).placeholder(if provider == Provider::Infisical {
                "https://infisical.example.com"
            } else {
                "https://vault.example.com"
            })
        });
        let subs = vec![
            cx.observe(&settings, |_, _, cx| cx.notify()),
            cx.observe(&workspace, |_, _, cx| cx.notify()),
            cx.subscribe(&first, |_, _, _: &InputEvent, cx| cx.notify()),
            cx.subscribe(&second, |_, _, _: &InputEvent, cx| cx.notify()),
            cx.subscribe(&server, |_, _, _: &InputEvent, cx| cx.notify()),
        ];
        Self {
            provider,
            settings,
            workspace,
            first,
            second,
            region: Region::default(),
            server,
            _subs: subs,
        }
    }

    fn typed(input: &Entity<InputState>, cx: &App) -> String {
        input.read(cx).value().to_string()
    }

    /// The address the token is for: the cloud picked, or the one typed. Empty for the US cloud.
    fn server_chosen(&self, cx: &App) -> String {
        match (self.region, self.provider) {
            (Region::Us, _) => String::new(),
            (Region::Eu, Provider::Infisical) => infisical::EU.into(),
            (Region::Eu, _) => bws::EU.into(),
            (Region::Own, _) => Self::typed(&self.server, cx).trim().to_string(),
        }
    }

    /// The picker of the service's server, and the address field for one's own.
    fn server_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let this = cx.entity();
        let own = self.region == Region::Own;
        h_flex()
            .pl(px(32.))
            .gap_2()
            .child(crate::ui::segmented(
                "secrets-server",
                vec![
                    (Region::Us, t!("managers-server-us")),
                    (Region::Eu, t!("managers-server-eu")),
                    (Region::Own, t!("managers-server-own")),
                ],
                self.region,
                move |region, _, cx| {
                    this.update(cx, |s, cx| {
                        s.region = region;
                        cx.notify();
                    })
                },
                cx,
            ))
            .when(own, |el| {
                el.child(
                    div().flex_1().child(
                        Input::new(&self.server)
                            .id("secrets-server-address")
                            .small(),
                    ),
                )
            })
            .into_any_element()
    }

    /// Whether the server part is filled in.
    fn server_given(&self, cx: &App) -> bool {
        self.region != Region::Own || !Self::typed(&self.server, cx).trim().is_empty()
    }

    fn clear(&self, window: &mut Window, cx: &mut Context<Self>) {
        for input in [&self.first, &self.second] {
            input.update(cx, |s, cx| s.set_value("", window, cx));
        }
    }

    /// Save what's typed: a token, or unlock with the master password.
    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let first = Self::typed(&self.first, cx);
        let provider = self.provider;
        match provider {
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
                let server = self.server_chosen(cx);
                self.settings.update(cx, |s, cx| {
                    s.managers_do(
                        move || providers::bitwarden_secrets_save_token(&token, &server),
                        |ws, cx| {
                            ws.settings.secrets.bitwarden_secrets = true;
                            ws.save_settings(cx);
                        },
                        cx,
                    )
                });
            }
            Provider::Doppler => {
                let token = Zeroizing::new(first);
                self.settings.update(cx, |s, cx| {
                    s.managers_do(
                        move || doppler::save(&token).map(|_| ()),
                        |ws, cx| {
                            ws.settings.secrets.doppler = true;
                            ws.save_settings(cx);
                        },
                        cx,
                    )
                });
            }
            Provider::Infisical => {
                let secret = Zeroizing::new(Self::typed(&self.second, cx));
                let server = self.server_chosen(cx);
                self.settings.update(cx, |s, cx| {
                    s.managers_do(
                        move || infisical::save(&first, &secret, &server),
                        |ws, cx| {
                            ws.settings.secrets.infisical = true;
                            ws.save_settings(cx);
                        },
                        cx,
                    )
                });
            }
            Provider::Trek | Provider::Vault => {}
        }
        // Typed secrets leave the fields at once, whatever happens next.
        self.clear(window, cx);
    }

    /// Forget what Trek holds for the provider: a token (`name`: which of Doppler's), or the
    /// session key.
    fn forget(&mut self, name: Option<String>, cx: &mut Context<Self>) {
        let provider = self.provider;
        // Whether a token is still there (one of Doppler's several forgotten leaves the others).
        let left = Arc::new(AtomicBool::new(false));
        let some = left.clone();
        self.settings.update(cx, |s, cx| {
            s.managers_do(
                move || {
                    match provider {
                        Provider::OnePassword => providers::one_password_forget_token(),
                        Provider::Bitwarden => providers::bitwarden_lock(),
                        Provider::BitwardenSecrets => providers::bitwarden_secrets_forget_token(),
                        Provider::Doppler => {
                            left.store(doppler::forget(name.as_deref()), Ordering::Release)
                        }
                        Provider::Infisical => infisical::forget(),
                        Provider::Trek | Provider::Vault => {}
                    }
                    Ok(())
                },
                move |ws, cx| {
                    // Without its token or session, it can't be on.
                    if !some.load(Ordering::Acquire) {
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
        let installed = probe.is_some_and(|p| p.installed(provider));
        let installer = probe.and_then(|p| p.installer(provider));
        let install_failed = install_failed
            .filter(|(p, _)| *p == provider && !installed)
            .map(|(_, why)| why);
        let ready = probe.is_some_and(|p| usable(provider, p));
        let error_line = error.map(|why| {
            let why = why.shown().into_owned();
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
        let save = |label: String, enabled: bool, cx: &mut Context<Self>| {
            Button::new("secrets-sheet-save")
                .small()
                .primary()
                .loading(busy)
                .disabled(!enabled || busy)
                .label(label)
                .on_click(cx.listener(|this, _, window, cx| this.save(window, cx)))
        };
        let program = provider.program().unwrap_or_default();
        let install = SettingsView::step(
            1,
            installed,
            match provider {
                Provider::OnePassword => t!("managers-step-1password"),
                Provider::Bitwarden => t!("managers-step-bitwarden"),
                Provider::Doppler => t!("managers-step-doppler"),
                Provider::Infisical => t!("managers-step-infisical"),
                _ => t!("managers-step-bws"),
            },
            match (&install_failed, installer) {
                _ if installed => t!("managers-on-this-computer"),
                _ if installing == Some(provider) => match installer {
                    Some(how) if how.download.is_some() => t!(
                        "managers-installing-from",
                        program = program,
                        brand = brand(provider)
                    ),
                    Some(how) => t!(
                        "managers-installing-with",
                        program = program,
                        installer = how.name
                    ),
                    None => t!("managers-installing", program = program),
                },
                (Some(why), _) => t!("managers-install-failed", why = why.shown()),
                (None, Some(how)) => match how.download {
                    Some((version, _)) => t!(
                        "managers-runs-download",
                        program = program,
                        version = version,
                        brand = brand(provider)
                    ),
                    None => t!(
                        "managers-runs-install",
                        program = program,
                        installer = how.name,
                        command = command(&how)
                    ),
                },
                (None, None) => t!("managers-runs", program = program),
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
                                .label(match how.download {
                                    Some((_, size)) => t!(
                                        "managers-install-size",
                                        size = (size + 500_000) / 1_000_000
                                    ),
                                    None => t!("managers-install-with", installer = how.name),
                                })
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
                            .label(t!("managers-how-to-install"))
                            .on_click(move |_, _, cx| cx.open_url(install_page(provider))),
                    )
                    .child(
                        Button::new("secrets-sheet-check")
                            .small()
                            .ghost()
                            .icon(IconName::RefreshCw)
                            .label(t!("connections-check-again"))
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
                t!("managers-give"),
                t!("managers-give-note"),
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
            Provider::OnePassword => {
                let state = probe.map(|p| p.one_password.clone());
                let token = matches!(
                    state,
                    Some(OnePassword::ServiceAccount(_) | OnePassword::TokenLocked)
                );
                let desktop_ok =
                    matches!(&state, Some(OnePassword::DesktopApp(a)) if !a.is_empty());
                let connect_detail = match &state {
                    Some(OnePassword::ServiceAccount(Ok(url))) => {
                        t!("managers-1password-kept", url = url.shown())
                    }
                    Some(OnePassword::ServiceAccount(Err(why))) => {
                        t!("managers-1password-refused-why", why = why.shown())
                    }
                    Some(OnePassword::DesktopApp(a)) if !a.is_empty() => {
                        t!("managers-1password-app", accounts = listed(a))
                    }
                    _ => t!("managers-1password-connect"),
                };
                vec![
                    install,
                    v_flex()
                        .gap_2()
                        .child(SettingsView::step(
                            2,
                            desktop_ok || matches!(state, Some(OnePassword::ServiceAccount(Ok(_)))),
                            t!("connections-connect"),
                            connect_detail,
                            installed.then(|| {
                                Button::new("secrets-sheet-recheck")
                                    .small()
                                    .ghost()
                                    .icon(IconName::RefreshCw)
                                    .label(t!("connections-check-again"))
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
                                        .child(save(
                                            t!("managers-1password-use-account"),
                                            can && installed,
                                            cx,
                                        ))
                                })
                                .when(token, |el| {
                                    el.child(
                                        Button::new("secrets-1password-forget")
                                            .small()
                                            .ghost()
                                            .loading(busy)
                                            .destructive()
                                            .label(t!("managers-1password-remove"))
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
                let settings = self.settings.clone();
                vec![
                    install,
                    SettingsView::step(
                        2,
                        logged_in,
                        t!("managers-log-in"),
                        match &state {
                            Some(Bitwarden::Locked(e) | Bitwarden::Unlocked(e)) => {
                                t!("managers-bitwarden-logged-in", email = e)
                            }
                            _ => t!("managers-bitwarden-log-in-note"),
                        },
                        (installed && !logged_in).then(|| {
                            Button::new("secrets-bitwarden-login")
                                .small()
                                .outline()
                                .label(t!("managers-log-in-more"))
                                .on_click(move |_, _, cx| {
                                    settings.update(cx, |s, cx| s.log_in_to_bitwarden(cx))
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
                            t!("managers-bitwarden-unlock"),
                            if unlocked {
                                t!("managers-bitwarden-unlocked-note")
                            } else {
                                t!("managers-bitwarden-unlock-note")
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
                                        .child(save(t!("managers-unlock"), can && logged_in, cx))
                                })
                                .when(unlocked, |el| {
                                    el.child(
                                        Button::new("secrets-bitwarden-lock")
                                            .small()
                                            .outline()
                                            .label(t!("managers-lock"))
                                            .on_click(
                                                cx.listener(|this, _, _, cx| this.forget(None, cx)),
                                            ),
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
                            t!("managers-bws-token"),
                            match &state {
                                Some(BitwardenSecrets::Token(Ok((n, Some(server))))) => {
                                    t!("managers-bws-kept", server = host_of(server), count = *n)
                                }
                                Some(BitwardenSecrets::Token(Ok((n, None)))) => {
                                    t!("managers-bws-kept-us", count = *n)
                                }
                                Some(BitwardenSecrets::Token(Err(why))) => {
                                    t!("managers-bws-refused", why = why.shown())
                                }
                                _ => t!("managers-bws-connect"),
                            },
                            None,
                            cx,
                        ))
                        .when(!token, |el| el.child(self.server_row(cx)))
                        .child(
                            h_flex()
                                .pl(px(32.))
                                .gap_2()
                                .when(!token, |el| {
                                    let can = !Self::typed(&self.first, cx).trim().is_empty()
                                        && self.server_given(cx);
                                    el.child(field(&self.first, "secrets-bws-token"))
                                        .child(save(t!("managers-bws-save"), can && installed, cx))
                                })
                                .when(token, |el| {
                                    el.child(
                                        Button::new("secrets-bws-forget")
                                            .small()
                                            .ghost()
                                            .loading(busy)
                                            .destructive()
                                            .label(t!("managers-bws-remove"))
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
            Provider::Doppler => {
                let state = probe.map(|p| p.doppler.clone());
                let tokens = match &state {
                    Some(Doppler::Tokens(all)) => all.clone(),
                    _ => vec![],
                };
                let locked = matches!(state, Some(Doppler::TokenLocked));
                let can = !Self::typed(&self.first, cx).trim().is_empty();
                let rows = tokens.iter().enumerate().map(|(i, (config, took))| {
                    let gone = config.to_string();
                    h_flex()
                        .pl(px(32.))
                        .gap_2()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .font_family(cx.theme().mono_font_family.clone())
                                .text_size(px(text::LABEL))
                                .child(config.shown().into_owned()),
                        )
                        .child(div().text_size(px(text::LABEL)).text_color(muted).child(
                            match took {
                                Ok(()) => t!("connections-connected"),
                                Err(why) => t!("managers-doppler-refused", why = why.shown()),
                            },
                        ))
                        .child(
                            Button::new(SharedString::from(format!("secrets-doppler-remove-{i}")))
                                .small()
                                .ghost()
                                .disabled(busy)
                                .destructive()
                                .label(t!("settings-remove"))
                                .on_click(cx.listener({
                                    move |this, _, _, cx| this.forget(Some(gone.clone()), cx)
                                })),
                        )
                        .into_any_element()
                });
                let rows: Vec<AnyElement> = rows.collect();
                vec![
                    install,
                    v_flex()
                        .gap_2()
                        .child(SettingsView::step(
                            2,
                            ready,
                            t!("managers-doppler-tokens"),
                            t!("managers-doppler-connect"),
                            None,
                            cx,
                        ))
                        .children(rows)
                        .child(
                            h_flex()
                                .pl(px(32.))
                                .gap_2()
                                .child(field(&self.first, "secrets-doppler-token"))
                                .child(save(t!("connections-add"), can && installed, cx))
                                .when(locked, |el| {
                                    el.child(
                                        Button::new("secrets-doppler-forget")
                                            .small()
                                            .ghost()
                                            .disabled(busy)
                                            .destructive()
                                            .label(t!("managers-doppler-remove"))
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
            Provider::Infisical => {
                let state = probe.map(|p| p.infisical.clone());
                let kept = matches!(
                    state,
                    Some(Infisical::Identity(..) | Infisical::IdentityLocked)
                );
                let can = !Self::typed(&self.first, cx).trim().is_empty()
                    && !Self::typed(&self.second, cx).trim().is_empty()
                    && self.server_given(cx);
                vec![
                    install,
                    v_flex()
                        .gap_2()
                        .child(SettingsView::step(
                            2,
                            ready,
                            t!("managers-infisical-identity"),
                            match &state {
                                Some(Infisical::Identity(server, Ok(()))) => {
                                    t!("managers-infisical-kept", server = host_of(server))
                                }
                                Some(Infisical::Identity(_, Err(why))) => {
                                    t!("managers-infisical-refused-why", why = why.shown())
                                }
                                _ => t!("managers-infisical-connect"),
                            },
                            None,
                            cx,
                        ))
                        .when(!kept, |el| {
                            el.child(self.server_row(cx)).child(
                                h_flex()
                                    .pl(px(32.))
                                    .gap_2()
                                    .child(div().flex_1().child(
                                        Input::new(&self.first).id("secrets-infisical-id").small(),
                                    ))
                                    .child(field(&self.second, "secrets-infisical-secret"))
                                    .child(save(t!("connections-save"), can && installed, cx)),
                            )
                        })
                        .when(kept, |el| {
                            el.child(
                                h_flex().pl(px(32.)).child(
                                    Button::new("secrets-infisical-forget")
                                        .small()
                                        .ghost()
                                        .loading(busy)
                                        .destructive()
                                        .label(t!("managers-infisical-remove"))
                                        .on_click(
                                            cx.listener(|this, _, _, cx| this.forget(None, cx)),
                                        ),
                                ),
                            )
                        })
                        .children(error_line)
                        .into_any_element(),
                    give(3, cx),
                ]
            }
            Provider::Trek | Provider::Vault => vec![],
        }
    }
}

impl Render for ManagerSheet {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let probe = self.settings.read(cx).managers.probe.value.clone();
        let on = self.workspace.read(cx).settings.secrets.on(self.provider);
        let (tone, words, detail) = status(self.provider, probe.as_ref(), on);
        let muted = cx.theme().muted_foreground;
        // Every provider's sheet ends with it: how a use goes.
        let how = t!("managers-how");
        #[cfg(any(test, feature = "test-support"))]
        super::shown::text(&how);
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
                    .child(how),
            )
    }
}

/// The most requests Activity lists; the export has them all.
const SHOWN: usize = 200;

/// Activity: the audit log and the grants.
pub(crate) struct ActivitySheet {
    workspace: Entity<Workspace>,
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
        // Something else may have changed the file since it was last read.
        workspace.update(cx, |ws, _| ws.logs_doubtful());
        Self {
            _subs: vec![
                cx.observe(&settings, |_, _, cx| cx.notify()),
                cx.observe(&workspace, |_, _, cx| cx.notify()),
            ],
            workspace,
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
                    Ok(()) => t!(
                        "managers-activity-exported",
                        path = path.display().to_string()
                    ),
                    Err(e) => t!("passwords-export-failed", error = e),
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
            t!(
                "managers-event-time",
                date = crate::time::short_date(at, &chrono::Local).shown(),
                time = t.with_timezone(&chrono::Local).format("%H:%M").to_string()
            )
        })
        .unwrap_or_default()
}

/// An event's name in the list (`audit::Kind::label` is what the export has).
fn kind_name(kind: Option<audit::Kind>) -> String {
    use audit::Kind;
    match kind {
        Some(Kind::Requested) => t!("managers-event-requested"),
        Some(Kind::Allowed) => t!("managers-event-allowed"),
        Some(Kind::Denied) => t!("managers-event-denied"),
        Some(Kind::Unanswered) => t!("managers-event-unanswered"),
        Some(Kind::Used) => t!("managers-event-used"),
        Some(Kind::Failed) => t!("managers-event-failed"),
        Some(Kind::Refused) => t!("managers-event-refused"),
        Some(Kind::Granted) => t!("managers-event-granted"),
        Some(Kind::Revoked) => t!("managers-event-revoked"),
        Some(Kind::PurchaseRequested) => t!("managers-event-purchase-requested"),
        Some(Kind::PurchaseApproved) => t!("managers-event-purchase-approved"),
        Some(Kind::ProviderApproved) => t!("managers-event-provider-approved"),
        Some(Kind::CheckoutOpened) => t!("managers-event-checkout-opened"),
        Some(Kind::CredentialIssued) => t!("managers-event-card-issued"),
        Some(Kind::Filled) => t!("managers-event-filled"),
        Some(Kind::PurchaseOutcome) => t!("managers-event-purchase-ended"),
        Some(Kind::Altered) => t!("managers-event-altered"),
        None => t!("managers-event-other"),
    }
}

/// What the log's state says, if anything is wrong with it.
pub(crate) fn integrity_line(i: &audit::Integrity) -> Option<String> {
    match i {
        audit::Integrity::Intact | audit::Integrity::Empty => None,
        audit::Integrity::Broken(_) => Some(t!("managers-log-broken")),
        audit::Integrity::Truncated => Some(t!("managers-log-cut")),
        audit::Integrity::Unchecked => Some(t!("managers-log-unchecked")),
    }
}

impl Render for ActivitySheet {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let muted = theme.muted_foreground;
        // Read in the background: what was read before shows until then.
        let log = self.workspace.update(cx, |ws, cx| ws.activity(cx));
        let reading = log.is_none();
        let ws = self.workspace.read(cx);
        let grants_now: Vec<Grant> = ws.secret_grants(None);
        let grant_rows: Vec<AnyElement> = grants_now
            .iter()
            .enumerate()
            .map(|(i, g)| {
                let line = ws.secret_grant_line(g, true);
                let grant = g.clone();
                let workspace = self.workspace.clone();
                h_flex()
                    .w_full()
                    .gap_2()
                    .py(px(4.))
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
                            .label(t!("managers-activity-revoke"))
                            .on_click(move |_, _, cx| {
                                workspace.update(cx, |ws, cx| ws.secret_revoke(&grant, cx))
                            }),
                    )
                    .into_any_element()
            })
            .collect();
        let event_rows: Vec<AnyElement> = (log.iter().flat_map(|log| &log.0))
            .take(SHOWN)
            .enumerate()
            .map(|(i, e)| {
                let kind = kind_name(e.kind);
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
                    .py(px(6.))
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
                                .pl(px(188.)) // scale: ok, under the words, past the mark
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
            .when_some(
                log.as_ref().and_then(|log| integrity_line(&log.1)),
                |el, line| {
                    el.child(
                        div()
                            .id("secrets-activity-tampered")
                            .test_support()
                            .text_size(px(text::LABEL))
                            .text_color(crate::palette::red(cx))
                            .child(line),
                    )
                },
            )
            .child(
                div()
                    .text_size(px(text::BODY))
                    .font_weight(FontWeight::MEDIUM)
                    .child(t!("managers-activity-grants")),
            )
            .child(if grant_rows.is_empty() {
                div()
                    .text_size(px(text::LABEL))
                    .text_color(muted)
                    .child(t!("managers-activity-no-grants"))
                    .into_any_element()
            } else {
                v_flex().children(grant_rows).into_any_element()
            })
            .child(
                div()
                    .pt_2()
                    .text_size(px(text::BODY))
                    .font_weight(FontWeight::MEDIUM)
                    .child(t!("managers-activity-requests")),
            )
            .child(if event_rows.is_empty() {
                div()
                    .text_size(px(text::LABEL))
                    .text_color(muted)
                    .child(if reading {
                        t!("connections-reading")
                    } else {
                        t!("managers-activity-none")
                    })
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
    use super::{ManagersProbe, Tone, integrity_line, line, status, usable, yours};
    use trek_core::secrets::Provider;
    use trek_core::secrets::audit;
    use trek_core::secrets::providers::{Bitwarden, BitwardenSecrets, OnePassword};

    fn probe() -> ManagersProbe {
        ManagersProbe {
            one_password: OnePassword::NotInstalled,
            bitwarden: Bitwarden::NotInstalled,
            bitwarden_secrets: BitwardenSecrets::NotInstalled,
            doppler: super::Doppler::NotInstalled,
            infisical: super::Infisical::NotInstalled,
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
        p.bitwarden_secrets = BitwardenSecrets::Token(Ok((2, None)));
        assert_eq!(
            status(Provider::BitwardenSecrets, Some(&p), true),
            (Tone::Good, "Connected".into(), Some("2 projects".into()))
        );
    }

    #[test]
    fn the_users_own_come_first_and_nothing_known_moves() {
        use Provider::*;
        // On this computer, in the list's order.
        assert_eq!(yours(&[], &[Doppler, Bitwarden]), [Bitwarden, Doppler]);
        // What was drawn before the computer was looked at keeps its place, and is there once.
        assert_eq!(
            yours(&[Infisical], &[OnePassword, Infisical]),
            [Infisical, OnePassword]
        );
        assert_eq!(yours(&[BitwardenSecrets], &[]), [BitwardenSecrets]);
        // Nothing yet: the ones for a person's own passwords, never an empty section.
        assert_eq!(yours(&[], &[]), [OnePassword, Bitwarden]);
    }

    #[test]
    fn bitwardens_two_products_are_told_apart() {
        assert_eq!(
            line(Provider::BitwardenSecrets),
            "For teams and servers. Not your password vault."
        );
        assert_eq!(line(Provider::Bitwarden), "");
        assert!(super::about(Provider::BitwardenSecrets).contains("bws://"));
        assert_eq!(super::brand(Provider::BitwardenSecrets), "Bitwarden");
    }

    #[test]
    fn a_key_says_where_its_allowed_and_when_it_was_used() {
        use super::about_key;
        let grant = |project: &str, pattern: &str| super::Grant {
            project: project.into(),
            bot: None,
            pattern: pattern.into(),
            modes: vec![],
            hosts: None,
            until: None,
            made: 0,
            seal: String::new(),
            exact: None,
        };
        assert_eq!(
            about_key("GITHUB_TOKEN", &[], Some(&[])),
            "Asks you before each use · not used yet"
        );
        // Before the log is read, nothing is said about when.
        assert_eq!(
            about_key("GITHUB_TOKEN", &[], None),
            "Asks you before each use"
        );
        let grants = [
            grant("a", "keychain://GITHUB_TOKEN"),
            grant("a", "keychain://GITHUB_TOKEN"),
            grant("b", "keychain://GITHUB_TOKEN"),
            grant("c", "keychain://GITHUB_TOKEN_2"),
        ];
        let used = audit::Event {
            at: chrono::Utc::now().timestamp_millis() - 3 * 3_600_000,
            kind: Some(audit::Kind::Used),
            references: vec!["keychain://GITHUB_TOKEN".into()],
            ..Default::default()
        };
        assert_eq!(
            about_key("GITHUB_TOKEN", &grants, Some(std::slice::from_ref(&used))),
            "Allowed in 2 projects · used 3h ago"
        );
        assert_eq!(
            about_key("GITHUB_TOKEN_2", &grants, Some(&[used])),
            "Allowed in 1 project · not used yet"
        );
        // One bot's, beside a project's and alone.
        let for_bot = |id: &str| super::Grant {
            bot: Some(id.into()),
            ..grant("", "keychain://GITHUB_TOKEN")
        };
        assert_eq!(
            about_key("GITHUB_TOKEN", &[for_bot("x"), for_bot("x")], Some(&[])),
            "Allowed for 1 bot · not used yet"
        );
        assert_eq!(
            about_key(
                "GITHUB_TOKEN",
                &[grants[0].clone(), for_bot("x"), for_bot("y")],
                Some(&[])
            ),
            "Allowed in 1 project and for 2 bots · not used yet"
        );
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
