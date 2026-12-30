//! Settings › Connections › App Store Connect (`trek_core::app_store_connect`): a row of the same
//! shape as Paper's and Figma's, and the sheet its Set up opens. Trek builds asc-mcp from its
//! pinned, checksummed source; the user's API key (issuer ID, key ID, `.p8`) goes to the Keychain
//! and nowhere else, whether they pick one Trek found (the one this repo's TestFlight script
//! uses, say) or choose the file; and they pick which parts of App Store Connect agents get.
//! Nothing here shows more of the key than its ids' first four characters.

use super::connections::Tone;
use super::{Probe, SettingsView};
use crate::scale::text;
use crate::workspace::{Workspace, app_store_connect as running};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, IconName, Sizable as _, WindowExt as _, h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::path::PathBuf;
use trek_core::app_store_connect::{self as asc, FoundKey, Stored};
use trek_i18n::{Said, said, t};

/// The key as Settings knows it: never the key itself.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) enum KeyState {
    #[default]
    None,
    /// Saved by another build of Trek: readable once the user allows it.
    Locked,
    /// In the Keychain: its ids, masked.
    Saved { key_id: String, issuer: String },
}

/// What the row reads off the main thread: whether asc-mcp is built, the key, and keys found on
/// this computer.
#[derive(Debug, Clone, Default)]
pub(crate) struct AscProbe {
    pub installed: bool,
    pub key: KeyState,
    pub found: Vec<FoundKey>,
}

/// An install under way, or why the last one failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Install {
    Running(asc::Step),
    Failed(Said),
}

/// The row's state on the Settings view.
#[derive(Default)]
pub(crate) struct AscRow {
    pub(super) probe: Probe<AscProbe>,
    pub(crate) install: Option<Install>,
    install_task: Option<Task<()>>,
    /// A key being saved, removed or unlocked.
    busy: bool,
    /// Why the last save didn't go through, for the sheet.
    pub(crate) error: Option<Said>,
}

fn key_state(stored: Stored) -> KeyState {
    match stored {
        Stored::None => KeyState::None,
        Stored::Locked => KeyState::Locked,
        Stored::Found(c) => KeyState::Saved {
            key_id: asc::masked(&c.key_id),
            issuer: asc::masked(&c.issuer_id),
        },
    }
}

/// The row's status line: its state in a word or two, then what else is known.
pub(crate) fn status(
    probe: Option<&AscProbe>,
    install: Option<&Install>,
    on: bool,
) -> (Tone, String, Option<String>) {
    match install {
        Some(Install::Running(asc::Step::Downloading)) => {
            return (
                Tone::Quiet,
                t!("connections-downloading"),
                Some(t!("asc-downloading", version = asc::VERSION)),
            );
        }
        Some(Install::Running(asc::Step::Building)) => {
            return (
                Tone::Quiet,
                t!("asc-building"),
                Some(t!("asc-building-note")),
            );
        }
        Some(Install::Failed(why)) => {
            return (
                Tone::Bad,
                t!("connections-install-failed"),
                Some(why.shown().into_owned()),
            );
        }
        None => {}
    }
    let Some(p) = probe else {
        return (Tone::Quiet, t!("connections-checking"), None);
    };
    if !p.installed {
        return (
            Tone::Quiet,
            t!("connections-not-installed"),
            Some(t!("asc-builds", version = asc::VERSION)),
        );
    }
    match &p.key {
        KeyState::None => {
            let found = p.found.first().map(|k| {
                t!(
                    "asc-found",
                    key = asc::masked(&k.key_id),
                    source = &k.source
                )
            });
            (
                Tone::NeedsYou,
                t!("asc-needs-key"),
                found.or(Some(t!("asc-needs-key-how"))),
            )
        }
        KeyState::Locked => (
            Tone::NeedsYou,
            t!("managers-allow-access"),
            Some(t!("asc-locked")),
        ),
        KeyState::Saved { key_id, .. } if !on => (
            Tone::Quiet,
            t!("settings-off"),
            Some(t!("asc-key-kept", key_id = key_id)),
        ),
        KeyState::Saved { key_id, .. } => (
            Tone::Good,
            t!("connections-connected"),
            Some(t!("asc-key", key_id = key_id)),
        ),
    }
}

/// The project folders Trek knows, for the scripts that name a key.
fn project_folders(ws: &Workspace) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = ws.projects.iter().map(|p| p.path.clone()).collect();
    if let Ok(here) = std::env::current_dir()
        && here.join(".git").exists()
        && !out.contains(&here)
    {
        out.push(here);
    }
    out
}

impl SettingsView {
    /// Read the key's state and look for keys, unless that's fresh or being read.
    pub(super) fn probe_app_store_connect(&mut self, cx: &mut Context<Self>) {
        let p = &mut self.asc.probe;
        if p.fresh || p.task.is_some() {
            return;
        }
        let projects = project_folders(self.workspace.read(cx));
        let (tx, rx) = async_channel::bounded(1);
        trek_core::runtime().spawn_blocking(move || {
            let home = trek_core::paths::home();
            let probe = AscProbe {
                installed: running::installed(),
                key: key_state(asc::load()),
                found: asc::find_keys(&home, &projects, &|name| std::env::var(name).ok()),
            };
            let _ = tx.send_blocking(probe);
        });
        p.task = Some(cx.spawn(async move |this, cx| {
            let Ok(probe) = rx.recv().await else { return };
            let _ = this.update(cx, |this, cx| {
                let p = &mut this.asc.probe;
                p.value = Some(probe);
                p.fresh = true;
                p.task = None;
                cx.notify();
            });
        }));
    }

    /// Build the pinned asc-mcp, on a thread of its own (minutes).
    pub(crate) fn install_app_store_connect(&mut self, cx: &mut Context<Self>) {
        if matches!(self.asc.install, Some(Install::Running(_))) {
            return;
        }
        self.asc.install = Some(Install::Running(asc::Step::Downloading));
        let (tx, rx) = async_channel::unbounded::<Result<Option<asc::Step>, Said>>();
        std::thread::Builder::new()
            .name("asc-mcp install".into())
            .spawn(move || {
                let steps = tx.clone();
                let done = asc::install(&|step| {
                    let _ = steps.send_blocking(Ok(Some(step)));
                });
                let _ = tx.send_blocking(done.map(|()| None));
            })
            .ok();
        self.asc.install_task = Some(cx.spawn(async move |this, cx| {
            while let Ok(news) = rx.recv().await {
                let finished = !matches!(news, Ok(Some(_)));
                let _ = this.update(cx, |this, cx| {
                    match news {
                        Ok(Some(step)) => this.asc.install = Some(Install::Running(step)),
                        Ok(None) => {
                            tracing::info!("asc-mcp {} installed", asc::VERSION);
                            this.asc.install = None;
                            this.asc.probe.invalidate();
                        }
                        Err(why) => {
                            tracing::warn!("asc-mcp install failed: {why}");
                            this.asc.install = Some(Install::Failed(why));
                        }
                    }
                    cx.notify();
                });
                if finished {
                    break;
                }
            }
            let _ = this.update(cx, |this, _| this.asc.install_task = None);
        }));
        cx.notify();
    }

    /// Keep `credentials` (read and checked off the main thread by `make`) in the Keychain, and
    /// turn App Store Connect on: the user chose this key for it.
    fn save_app_store_connect_key(
        &mut self,
        make: impl FnOnce() -> Result<asc::Credentials, Said> + Send + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.asc.busy {
            return;
        }
        self.asc.busy = true;
        self.asc.error = None;
        let saved = trek_core::runtime().spawn_blocking(move || {
            let credentials = make()?;
            asc::save(&credentials).map_err(|e| said!("asc-not-saved", error = Said::of(&*e)))?;
            Ok::<_, Said>(())
        });
        cx.spawn_in(window, async move |this, cx| {
            let saved = saved.await.unwrap_or_else(|e| Err(e.to_string().into()));
            let _ = this.update_in(cx, |this, window, cx| {
                this.asc.busy = false;
                match saved {
                    Ok(()) => {
                        running::stop();
                        this.workspace.update(cx, |ws, cx| {
                            ws.settings.tools.app_store_connect = true;
                            ws.save_settings(cx);
                        });
                        crate::toast::push(window, t!("asc-saved"), cx);
                    }
                    Err(why) => this.asc.error = Some(why),
                }
                this.asc.probe.invalidate();
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// Forget the key, and turn App Store Connect off.
    fn remove_app_store_connect_key(&mut self, cx: &mut Context<Self>) {
        if self.asc.busy {
            return;
        }
        self.asc.busy = true;
        running::stop();
        self.workspace.update(cx, |ws, cx| {
            ws.settings.tools.app_store_connect = false;
            ws.save_settings(cx);
        });
        let removed = trek_core::runtime().spawn_blocking(asc::remove);
        cx.spawn(async move |this, cx| {
            let removed = removed.await;
            let _ = this.update(cx, |this, cx| {
                this.asc.busy = false;
                if let Ok(Err(e)) = removed {
                    this.asc.error = Some(said!("asc-not-removed", error = Said::of(&*e)));
                }
                this.asc.probe.invalidate();
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// Let macOS ask the user whether this build may read the key another one saved.
    fn unlock_app_store_connect_key(&mut self, cx: &mut Context<Self>) {
        if self.asc.busy {
            return;
        }
        self.asc.busy = true;
        let unlocked = trek_core::runtime().spawn_blocking(asc::unlock);
        cx.spawn(async move |this, cx| {
            let _ = unlocked.await;
            let _ = this.update(cx, |this, cx| {
                this.asc.busy = false;
                running::stop();
                this.asc.probe.invalidate();
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// Whether App Store Connect's server is on this Mac, or on its way; `None` until it's
    /// been looked for.
    pub(super) fn app_store_connect_here(&mut self, cx: &mut Context<Self>) -> Option<bool> {
        self.probe_app_store_connect(cx);
        let installing = matches!(self.asc.install, Some(Install::Running(_)));
        self.asc
            .probe
            .value
            .as_ref()
            .map(|p| p.installed || installing)
    }

    /// App Store Connect's row: its state, its next step, Set up, and (with a key) its switch.
    pub(super) fn app_store_connect_row(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let on = self.workspace.read(cx).settings.tools.app_store_connect;
        let probe = self.asc.probe.value.clone();
        let (tone, words, detail) = status(probe.as_ref(), self.asc.install.as_ref(), on);
        let installing = matches!(self.asc.install, Some(Install::Running(_)));
        let installed = probe.as_ref().is_some_and(|p| p.installed);
        let key = probe.as_ref().map(|p| p.key.clone()).unwrap_or_default();
        let step: Option<AnyElement> = match (&key, installed) {
            _ if installing => None,
            (_, false) if probe.is_some() => Some(
                Button::new("asc-install")
                    .small()
                    .outline()
                    .icon(IconName::ArrowDown)
                    .label(t!("connections-install"))
                    .on_click(cx.listener(|this, _, _, cx| this.install_app_store_connect(cx)))
                    .into_any_element(),
            ),
            (KeyState::Locked, true) => Some(
                Button::new("asc-unlock")
                    .small()
                    .outline()
                    .loading(self.asc.busy)
                    .label(t!("managers-allow-access"))
                    .on_click(cx.listener(|this, _, _, cx| this.unlock_app_store_connect_key(cx)))
                    .into_any_element(),
            ),
            _ => None,
        };
        let saved = matches!(key, KeyState::Saved { .. });
        let controls = h_flex()
            .gap_2()
            .children(step)
            .child(
                Button::new("asc-setup")
                    .small()
                    .ghost()
                    .label(if saved && installed {
                        t!("connections-details")
                    } else {
                        t!("connections-set-up")
                    })
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.open_app_store_connect_sheet(window, cx)
                    })),
            )
            .when(saved && installed, |el| {
                el.child(
                    div()
                        .pl_1()
                        .child(self.switch("app-store-connect", on, |s, v| {
                            s.tools.app_store_connect = v
                        })),
                )
            });
        Self::integration(
            Self::icon_mark(crate::assets::Lucide::Rocket, cx),
            "App Store Connect",
            "",
            Self::status_line("asc-status", tone, words, detail, cx),
            controls,
            cx,
        )
    }

    /// The sheet that sets App Store Connect up.
    pub(crate) fn open_app_store_connect_sheet(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.asc.probe.invalidate();
        self.asc.error = None;
        self.probe_app_store_connect(cx);
        let view = cx.entity();
        let workspace = self.workspace.clone();
        let sheet = cx.new(|cx| AscSheet::new(view, workspace, window, cx));
        window.open_dialog(cx, move |dialog, _, _| {
            dialog
                .title(t!("asc-title"))
                .w(px(600.))
                .child(sheet.clone())
                .footer(
                    gpui_kit::component::dialog::DialogFooter::new()
                        .gap_2()
                        .child(
                            Button::new("asc-keys-page")
                                .small()
                                .ghost()
                                .label(t!("asc-make-key"))
                                .on_click(|_, _, cx| cx.open_url(asc::KEYS_PAGE)),
                        )
                        .child(
                            Button::new("asc-about")
                                .small()
                                .ghost()
                                .label(t!("asc-about"))
                                .on_click(|_, _, cx| cx.open_url(asc::REPO)),
                        )
                        .child(
                            Button::new("asc-done")
                                .small()
                                .primary()
                                .label(t!("usage-picked"))
                                .on_click(|_, window, cx| window.close_dialog(cx)),
                        ),
                )
        });
    }
}

/// The sheet: install, the key, what agents get, what's asked every time.
pub(crate) struct AscSheet {
    settings: Entity<SettingsView>,
    issuer: Entity<InputState>,
    key_id: Entity<InputState>,
    /// The `.p8` chosen for a key typed in.
    key_file: Option<PathBuf>,
    _subs: Vec<Subscription>,
}

impl AscSheet {
    fn new(
        settings: Entity<SettingsView>,
        workspace: Entity<Workspace>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let issuer = cx.new(|cx| InputState::new(window, cx).placeholder(t!("asc-issuer-field")));
        let key_id = cx.new(|cx| InputState::new(window, cx).placeholder(t!("asc-key-field")));
        let subs = vec![
            cx.observe(&settings, |_, _, cx| cx.notify()),
            cx.observe(&workspace, |_, _, cx| cx.notify()),
            cx.subscribe(&issuer, |_, _, _: &InputEvent, cx| cx.notify()),
            cx.subscribe(&key_id, |_, _, _: &InputEvent, cx| cx.notify()),
        ];
        Self {
            settings,
            issuer,
            key_id,
            key_file: None,
            _subs: subs,
        }
    }

    /// Choose the `.p8`: its name gives the key ID.
    fn choose_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(t!("asc-choose").into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await
                && let Some(path) = paths.into_iter().next()
            {
                let _ = this.update_in(cx, |this, window, cx| {
                    let id = path
                        .file_name()
                        .and_then(|n| n.to_str())
                        .and_then(|n| n.strip_prefix("AuthKey_"))
                        .and_then(|n| n.strip_suffix(".p8"))
                        .filter(|id| asc::is_key_id(id))
                        .map(str::to_string);
                    if let Some(id) = id
                        && this.key_id.read(cx).value().trim().is_empty()
                    {
                        this.key_id.update(cx, |s, cx| s.set_value(id, window, cx));
                    }
                    this.key_file = Some(path);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn typed_issuer(&self, cx: &App) -> String {
        self.issuer.read(cx).value().trim().to_string()
    }

    /// Save a key Trek found, with the issuer its script names or the one typed.
    fn use_found(&mut self, key: FoundKey, window: &mut Window, cx: &mut Context<Self>) {
        let typed = self.typed_issuer(cx);
        self.settings.update(cx, |s, cx| {
            s.save_app_store_connect_key(
                move || key.credentials((!typed.is_empty()).then_some(typed.as_str())),
                window,
                cx,
            )
        });
    }

    /// Save the key typed in and chosen.
    fn save_typed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let issuer = self.typed_issuer(cx);
        let key_id = self.key_id.read(cx).value().trim().to_string();
        let Some(file) = self.key_file.clone() else {
            return;
        };
        self.settings.update(cx, |s, cx| {
            s.save_app_store_connect_key(
                move || {
                    FoundKey {
                        key_id: key_id.trim().to_ascii_uppercase(),
                        issuer_id: None,
                        path: file,
                        source: String::new(),
                    }
                    .credentials(Some(&issuer))
                },
                window,
                cx,
            )
        });
    }

    fn install_step(&self, probe: Option<&AscProbe>, cx: &mut Context<Self>) -> AnyElement {
        let s = self.settings.read(cx);
        let installed = probe.is_some_and(|p| p.installed);
        let install = s.asc.install.clone();
        let detail = match &install {
            Some(Install::Running(asc::Step::Downloading)) => t!("asc-step-downloading"),
            Some(Install::Running(asc::Step::Building)) => t!("asc-step-building"),
            Some(Install::Failed(why)) => why.shown().into_owned(),
            None if installed => t!("asc-step-installed", version = asc::VERSION),
            None => t!("asc-step-install-note", version = asc::VERSION),
        };
        let settings = self.settings.clone();
        let action = (!installed && !matches!(install, Some(Install::Running(_)))).then(|| {
            Button::new("asc-sheet-install")
                .small()
                .outline()
                .label(if matches!(install, Some(Install::Failed(_))) {
                    t!("connections-try-again")
                } else {
                    t!("connections-install")
                })
                .on_click(move |_, _, cx| {
                    settings.update(cx, |s, cx| s.install_app_store_connect(cx))
                })
                .into_any_element()
        });
        SettingsView::step(1, installed, t!("asc-step-install"), detail, action, cx)
    }

    fn key_step(&self, probe: Option<&AscProbe>, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let (busy, error) = {
            let s = self.settings.read(cx);
            let error = s.asc.error.as_ref().map(|e| e.shown().into_owned());
            (s.asc.busy, error)
        };
        let key = probe.map(|p| p.key.clone()).unwrap_or_default();
        let found = probe.map(|p| p.found.clone()).unwrap_or_default();
        let settings = self.settings.clone();
        match key {
            KeyState::Saved { key_id, issuer } => SettingsView::step(
                2,
                true,
                t!("asc-step-key"),
                t!("asc-step-kept", key_id = key_id, issuer = issuer),
                Some(
                    Button::new("asc-remove-key")
                        .small()
                        .ghost()
                        .loading(busy)
                        .destructive()
                        .label(t!("settings-remove"))
                        .on_click(move |_, _, cx| {
                            settings.update(cx, |s, cx| s.remove_app_store_connect_key(cx))
                        })
                        .into_any_element(),
                ),
                cx,
            ),
            KeyState::Locked => SettingsView::step(
                2,
                false,
                t!("asc-step-key"),
                t!("asc-step-locked"),
                Some(
                    Button::new("asc-sheet-unlock")
                        .small()
                        .outline()
                        .loading(busy)
                        .label(t!("managers-allow-access"))
                        .on_click(move |_, _, cx| {
                            settings.update(cx, |s, cx| s.unlock_app_store_connect_key(cx))
                        })
                        .into_any_element(),
                ),
                cx,
            ),
            KeyState::None => {
                let typed_issuer = self.typed_issuer(cx);
                let mut rows: Vec<AnyElement> = vec![];
                for (i, k) in found.iter().enumerate() {
                    let ready = k.issuer_id.is_some()
                        || asc::is_issuer_id(&typed_issuer.to_ascii_lowercase());
                    let key = asc::masked(&k.key_id);
                    let line = if k.issuer_id.is_some() {
                        t!("asc-found-with-issuer", key = key, source = &k.source)
                    } else {
                        t!("asc-found-no-issuer", key = key, source = &k.source)
                    };
                    #[cfg(any(test, feature = "test-support"))]
                    super::shown::text(&line);
                    let key = k.clone();
                    rows.push(
                        h_flex()
                            .w_full()
                            .gap_2()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_size(px(text::LABEL))
                                    .child(line),
                            )
                            .child(
                                Button::new(SharedString::from(format!("asc-use-found-{i}")))
                                    .small()
                                    .outline()
                                    .disabled(!ready || busy)
                                    .label(t!("asc-use-found"))
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.use_found(key.clone(), window, cx)
                                    })),
                            )
                            .into_any_element(),
                    );
                }
                let file_label = self
                    .key_file
                    .as_ref()
                    .and_then(|f| f.file_name())
                    .map(|n| n.to_string_lossy().to_string());
                let can_save = self.key_file.is_some()
                    && !typed_issuer.is_empty()
                    && !self.key_id.read(cx).value().trim().is_empty();
                let detail = if found.is_empty() {
                    t!("asc-step-key-note")
                } else {
                    t!("asc-step-key-found")
                };
                v_flex()
                    .gap_2()
                    .child(SettingsView::step(
                        2,
                        false,
                        t!("asc-step-key"),
                        detail,
                        None,
                        cx,
                    ))
                    .child(
                        v_flex()
                            .pl(px(32.))
                            .gap_2()
                            .children(rows)
                            .child(Input::new(&self.issuer).id("asc-issuer").small())
                            .child(
                                h_flex()
                                    .gap_2()
                                    .child(
                                        div().flex_1().child(
                                            Input::new(&self.key_id).id("asc-key-id").small(),
                                        ),
                                    )
                                    .child(
                                        Button::new("asc-choose-file")
                                            .small()
                                            .outline()
                                            .label(
                                                file_label.unwrap_or_else(|| t!("asc-choose-file")),
                                            )
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.choose_file(window, cx)
                                            })),
                                    )
                                    .child(
                                        Button::new("asc-save-key")
                                            .small()
                                            .primary()
                                            .loading(busy)
                                            .disabled(!can_save)
                                            .label(t!("asc-save-key"))
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.save_typed(window, cx)
                                            })),
                                    ),
                            )
                            .when_some(error, |el, why| {
                                #[cfg(any(test, feature = "test-support"))]
                                super::shown::text(&why);
                                el.child(
                                    div()
                                        .id("asc-key-error")
                                        .text_size(px(text::LABEL))
                                        .text_color(crate::palette::red(cx))
                                        .child(why),
                                )
                            }),
                    )
                    .text_color(theme.foreground)
                    .into_any_element()
            }
        }
    }

    fn areas_step(&self, cx: &mut Context<Self>) -> AnyElement {
        let workspace = self.settings.read(cx).workspace.clone();
        let chosen = workspace
            .read(cx)
            .settings
            .tools
            .app_store_connect_areas
            .clone();
        let on: Vec<&'static str> = asc::areas_on(chosen.as_deref())
            .iter()
            .map(|a| a.key)
            .collect();
        let muted = cx.theme().muted_foreground;
        let rows = asc::AREAS.iter().map(|area| {
            let (label, detail) = area_words(area);
            let checked = on.contains(&area.key);
            let workspace = workspace.clone();
            let key = area.key;
            h_flex()
                .w_full()
                .gap_3()
                .py(px(4.))
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .child(div().text_size(px(text::BODY)).child(label))
                        .child(
                            div()
                                .text_size(px(text::LABEL))
                                .text_color(muted)
                                .child(detail),
                        ),
                )
                .child(
                    Switch::new(SharedString::from(format!("asc-area-{key}")))
                        .checked(checked)
                        .on_click(move |v: &bool, _, cx| {
                            let v = *v;
                            workspace.update(cx, |ws, cx| {
                                let tools = &mut ws.settings.tools;
                                let mut keys: Vec<String> =
                                    asc::areas_on(tools.app_store_connect_areas.as_deref())
                                        .iter()
                                        .map(|a| a.key.to_string())
                                        .filter(|k| k != key)
                                        .collect();
                                if v {
                                    keys.push(key.to_string());
                                }
                                tools.app_store_connect_areas = Some(keys);
                                ws.save_settings(cx);
                            });
                        }),
                )
                .into_any_element()
        });
        v_flex()
            .gap_1()
            .child(SettingsView::step(
                3,
                !on.is_empty(),
                t!("asc-areas"),
                t!("asc-areas-note"),
                None,
                cx,
            ))
            .child(v_flex().pl(px(32.)).children(rows))
            .into_any_element()
    }
}

/// What the dialog around the sheet takes of the window's height: its margins, title and footer.
const SHEET_CHROME: f32 = 220.;

/// An area's name and what it holds, as the sheet shows them.
fn area_words(area: &asc::Area) -> (String, String) {
    match area.key {
        "releases" => (t!("asc-area-releases"), t!("asc-area-releases-note")),
        "testflight" => (t!("asc-area-testflight"), t!("asc-area-testflight-note")),
        "reviews" => (t!("asc-area-reviews"), t!("asc-area-reviews-note")),
        "pricing" => (t!("asc-area-pricing"), t!("asc-area-pricing-note")),
        "purchases" => (t!("asc-area-purchases"), t!("asc-area-purchases-note")),
        "store_page" => (t!("asc-area-store-page"), t!("asc-area-store-page-note")),
        "reports" => (t!("asc-area-reports"), t!("asc-area-reports-note")),
        _ => (area.label.into(), area.detail.into()),
    }
}

impl Render for AscSheet {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let probe = self.settings.read(cx).asc.probe.value.clone();
        let muted = cx.theme().muted_foreground;
        // What every agent's call waits on the user for.
        let asked = t!("asc-asked");
        #[cfg(any(test, feature = "test-support"))]
        super::shown::text(&asked);
        // Taller than a small window: it scrolls between the dialog's title and footer, which
        // take about this much of the window, rather than running off its bottom.
        let room = (window.viewport_size().height - px(SHEET_CHROME)).max(px(240.));
        v_flex()
            .id("asc-sheet")
            .test_support()
            .max_h(room)
            .overflow_y_scroll()
            .gap_4()
            .child(self.install_step(probe.as_ref(), cx))
            .child(self.key_step(probe.as_ref(), cx))
            .child(self.areas_step(cx))
            .child(
                div()
                    .text_size(px(text::LABEL))
                    .line_height(relative(1.5))
                    .text_color(muted)
                    .child(asked),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::{AscProbe, Install, KeyState, status};
    use crate::settings_view::connections::Tone;
    use std::path::PathBuf;
    use trek_core::app_store_connect::{FoundKey, Step};

    #[test]
    fn the_status_line_says_where_it_stands_and_never_the_key() {
        assert_eq!(status(None, None, false).1, "Checking…");
        let mut p = AscProbe::default();
        assert_eq!(status(Some(&p), None, false).1, "Not installed");
        assert_eq!(
            status(Some(&p), Some(&Install::Running(Step::Building)), false).1,
            "Building…"
        );
        let (tone, words, _) = status(Some(&p), Some(&Install::Failed("no Xcode".into())), false);
        assert_eq!((tone, words.as_str()), (Tone::Bad, "Couldn't install"));
        p.installed = true;
        p.found = vec![FoundKey {
            key_id: "4XFA2MCMZM".into(),
            issuer_id: None,
            path: PathBuf::from("/k/AuthKey_4XFA2MCMZM.p8"),
            source: "ios/scripts/testflight.sh".into(),
        }];
        let (tone, words, detail) = status(Some(&p), None, false);
        assert_eq!((tone, words.as_str()), (Tone::NeedsYou, "Needs an API key"));
        let detail = detail.unwrap();
        assert!(detail.contains("ios/scripts/testflight.sh"), "{detail}");
        assert!(
            !detail.contains("4XFA2MCMZM"),
            "only its first characters: {detail}"
        );
        p.key = KeyState::Saved {
            key_id: "4XFA••••".into(),
            issuer: "5724••••".into(),
        };
        assert_eq!(status(Some(&p), None, false).1, "Off");
        let (tone, words, detail) = status(Some(&p), None, true);
        assert_eq!((tone, words.as_str()), (Tone::Good, "Connected"));
        assert_eq!(detail.unwrap(), "Key 4XFA••••");
    }
}
