//! Trek — every agent, one trail.

pub mod activity;
pub mod add_agent;
pub mod agent_updates;
pub mod apple;
pub mod artifact;
pub use trek_assets::assets;
pub mod attachments;
pub mod background_strip;
pub mod background_use;
pub mod backgrounds;
pub mod basecamp;
pub use trek_brand as brand;
pub mod bots;
pub mod budget;
pub mod changes_card;
pub mod chrome;
mod clipboard;
pub mod clone_dialog;
pub mod come_back;
pub mod command_palette;
pub mod composer;
pub mod context_popover;
pub mod cost;
pub mod cover;
pub mod deep_link;
pub mod designs;
pub mod diff_review;
pub mod fluent;
mod quotes;
pub use trek_dictate as dictate;
pub mod editor;
pub mod feedback;
pub mod hub;
pub use trek_assets::file_icon;
pub use trek_assets::fonts;
pub use trek_format as format;
pub mod icons;
pub mod ide;
pub mod idle_sessions;
pub mod image_preview;
pub use trek_integrations as integrations;
pub use trek_ipc_ui as ipc;
#[cfg(windows)]
pub use trek_job as job;
pub mod keys;
pub use trek_languages as languages;
pub mod limit_bar;
pub use trek_line_breakdown as line_breakdown;
pub use trek_logging as logging;
mod long_picture;
pub mod lsp_client;
pub mod machines;
pub use trek_mascot as mascot;
pub use trek_math as math;
pub mod md;
pub mod memory_pressure;
pub use trek_mentions as mentions;
pub mod motion;
pub mod note_images;
pub mod notes;
pub mod onboarding;
pub mod power;
pub mod pr_card;
pub mod presence;
pub mod privacy;
pub use trek_palette as palette;
pub use trek_palette::scale;
pub mod panels;
pub mod paper;
pub mod paper_card;
pub mod permissions;
pub mod photos;
pub mod picture_size;
pub mod picture_zoom;
pub mod pictures;
pub mod plugins;
pub use trek_perf as perf;
pub mod icloud;
pub mod project_setup;
pub mod push;
pub mod remote;
pub mod root;
pub use trek_screenclip as screenclip;
pub mod seal_review;
pub mod server_card;
pub mod settings_view;
pub mod setup;
pub mod share;
pub use trek_shortcuts as shortcuts;
#[cfg(feature = "shots")]
pub mod shots;
pub mod sidebar;
pub mod single_instance;
pub mod speech;
pub mod study;
pub mod study_partner;
pub mod system;
pub mod tabs;
pub mod terminal_dock;
pub mod test_display;
pub mod themes;
pub mod there;
pub mod thread_menu;
pub mod thread_view;
pub mod thread_window;
pub mod wipe;
pub use trek_time as time;
pub mod toast;
pub mod tray;
pub mod ui;
pub mod update_card;
pub use trek_updater as updater;
#[cfg(target_os = "linux")]
pub mod linux_gtk;
#[cfg(target_os = "linux")]
pub mod linux_open_in;
pub mod video;
pub mod visualization;
pub mod wake;
pub use trek_window_place as window_place;
pub use trek_winlook as winlook;
#[cfg(any(windows, test, feature = "test-support"))]
pub mod winsys;
pub use trek_words as words;
// Trek's words in the user's language (docs/LOCALIZATION.md).
pub use trek_i18n as i18n;
use trek_i18n::t;
pub mod working_bar;
pub mod workspace;
pub mod worktree_apps_ui;
pub mod worktree_ui;
pub mod zoom;

// The capture build counts renders too, for its live checks (`renders`).
#[cfg(any(test, feature = "test-support", feature = "shots"))]
pub mod test_support;

use gpui_kit::component::highlighter::HighlightTheme;
use gpui_kit::component::{Theme, ThemeMode, ThemeRegistry};
use gpui_kit::*;
use trek_core::settings::ThemeChoice;

actions!(
    trek,
    [
        Quit,
        NewThread,
        OpenFolder,
        OpenSettings,
        CheckForUpdates,
        ToggleSidebar,
        SettleThread,
        TogglePlan,
        TakeSnapshot,
        CycleHandHolding,
        Interrupt,
        About,
        HideApp,
        Minimize,
        ToggleRightPanel,
        OpenPalette,
        OpenInNewWindow,
        OpenBeside,
        OpenBasecamp,
        CloseWindow,
        CloseTab,
        NextTab,
        PreviousTab,
        OpenNotes,
        OpenStudy,
        ToggleIde,
        ToggleIdeSearch,
        SwitchMode,
        QuickOpen,
        ToggleAiBar,
        ToggleTerminal,
        FocusScm,
        AddSelectionToChat,
        AddSelectionToNewChat,
        ShareThread,
        CopyThreadLink,
        CopyThreadMarkdown,
        CopyThreadFolder,
        NextNeedsYou,
        BackToLastPrompt,
        SendFeedback,
        ZoomIn,
        ZoomOut,
        ResetZoom,
        TerminalBigger,
        TerminalSmaller,
        TerminalActualSize,
        PreviewZoomIn,
        PreviewZoomOut,
        PreviewFit,
        AllowRequest,
        AllowRequestForSession,
        AlwaysAllowRequest,
        DenyRequest
    ]
);

pub fn apply_theme(choice: ThemeChoice, window: Option<&mut Window>, cx: &mut App) {
    // A Trek theme's own Night and Paper (`themes`), or the shipped ones.
    let (night, paper) = match themes::configs(cx) {
        Some((night, paper)) => (Some(night), Some(paper)),
        None => {
            let registry = ThemeRegistry::global(cx);
            (
                registry.themes().get("Trek Night").cloned(),
                registry.themes().get("Trek Paper").cloned(),
            )
        }
    };
    Theme::update(cx, |theme| {
        if let Some(n) = night {
            theme.dark_theme = n;
        }
        if let Some(p) = paper {
            theme.light_theme = p;
        }
    });
    match choice {
        ThemeChoice::Night => Theme::change(ThemeMode::Dark, window, cx),
        ThemeChoice::Paper => Theme::change(ThemeMode::Light, window, cx),
        ThemeChoice::System => Theme::sync_system_appearance(window, cx),
    }
    // Trek's theme files leave syntax colours out, so code blocks would keep the light palette on
    // Night: give each mode its own (the markdown views' highlighter follows it).
    Theme::update(cx, |theme| {
        theme.highlight_theme = if theme.mode.is_dark() {
            HighlightTheme::default_dark()
        } else {
            HighlightTheme::default_light()
        };
    });
    // Every clickable element is a Tab stop wearing the theme's focus ring (`ui::focus_ring`),
    // also those not made `keyboard_reachable` by hand: the keyboard reaches every control.
    let ring = ui::focus_ring(cx);
    cx.set_clickables_keyboard_reachable(Some(ring));
    // Loading a theme resets the rem to the theme file's size; put the user's back.
    if let Some(ws) = cx
        .try_global::<workspace::GlobalWorkspace>()
        .map(|g| g.0.clone())
    {
        let size = ws.read(cx).settings.appearance.ui_font_size();
        system::apply_ui_font_size(size, cx);
    }
}

pub fn set_theme(choice: ThemeChoice, window: &mut Window, cx: &mut App) {
    apply_theme(choice, Some(window), cx);
}

/// The menu bar, in the current language: built again when it changes (`system::sync`).
pub fn menus() -> Vec<Menu> {
    vec![
        Menu {
            name: t!("menu-trek").into(),
            items: vec![
                MenuItem::action(t!("menu-about"), About),
                MenuItem::action(t!("menu-check-for-updates"), CheckForUpdates),
                MenuItem::separator(),
                MenuItem::action(t!("menu-settings"), OpenSettings),
                MenuItem::separator(),
                MenuItem::action(t!("menu-hide"), HideApp),
                MenuItem::action(t!("menu-quit"), Quit),
            ],
            disabled: false,
            window_menu: false,
        },
        Menu {
            name: t!("menu-file").into(),
            items: vec![
                MenuItem::action(t!("menu-new-thread"), NewThread),
                MenuItem::action(t!("menu-open-folder"), OpenFolder),
            ],
            disabled: false,
            window_menu: false,
        },
        Menu {
            name: t!("menu-thread").into(),
            items: vec![
                MenuItem::action(t!("menu-next-needs-you"), NextNeedsYou),
                MenuItem::action(t!("menu-back-to-last-prompt"), BackToLastPrompt),
                MenuItem::separator(),
                MenuItem::action(t!("menu-open-in-new-window"), OpenInNewWindow),
                MenuItem::action(t!("menu-open-beside"), OpenBeside),
                MenuItem::separator(),
                MenuItem::action(t!("menu-share"), ShareThread),
                MenuItem::action(t!("menu-copy-link"), CopyThreadLink),
                MenuItem::action(t!("menu-copy-markdown"), CopyThreadMarkdown),
                MenuItem::action(t!("menu-copy-working-directory"), CopyThreadFolder),
                MenuItem::separator(),
                MenuItem::action(t!("menu-settle"), SettleThread),
                MenuItem::action(t!("menu-toggle-plan-mode"), TogglePlan),
                MenuItem::action(t!("menu-cycle-hand-holding"), CycleHandHolding),
                MenuItem::action(t!("menu-stop-agent"), Interrupt),
            ],
            disabled: false,
            window_menu: false,
        },
        Menu {
            name: t!("menu-view").into(),
            items: vec![
                MenuItem::action(t!("menu-search-and-commands"), OpenPalette),
                MenuItem::action(t!("menu-go-to-file"), QuickOpen),
                MenuItem::action(t!("menu-switch-agents-editor"), SwitchMode),
                MenuItem::action(t!("menu-basecamp"), OpenBasecamp),
                MenuItem::separator(),
                MenuItem::action(t!("menu-toggle-sidebar"), ToggleSidebar),
                MenuItem::action(t!("menu-toggle-tools-panel"), ToggleRightPanel),
                MenuItem::separator(),
                MenuItem::action(t!("menu-zoom-in"), ZoomIn),
                MenuItem::action(t!("menu-zoom-out"), ZoomOut),
                MenuItem::action(t!("menu-actual-size"), ResetZoom),
            ],
            disabled: false,
            window_menu: false,
        },
        Menu {
            name: t!("menu-window").into(),
            items: vec![
                MenuItem::action(t!("menu-minimize"), Minimize),
                MenuItem::action(t!("menu-close-window"), CloseWindow),
            ],
            disabled: false,
            window_menu: true,
        },
        Menu {
            name: t!("menu-help").into(),
            items: vec![MenuItem::action(t!("menu-send-feedback"), SendFeedback)],
            disabled: false,
            window_menu: false,
        },
    ]
}

/// Trek's key bindings: the table in `keys.rs`, which has each platform's keys.
pub fn key_bindings() -> Vec<KeyBinding> {
    let mut bindings = keys::bindings(keys::Group::App);
    bindings.extend(
        artifact::key_bindings()
            .into_iter()
            .chain(designs::key_bindings())
            .map(|b| b.with_meta(keys::TREK)),
    );
    bindings
}

pub fn run() {
    // The crash reporter (this executable again, started by `crashes`) is that and nothing else.
    trek_telemetry::crashes::run_if_reporter();
    // So is the ad blocker's builder.
    panels::browser_adblock::build::run_if_builder();
    // Before anything opens files or starts a process: those inherit it.
    let open_files = trek_core::open_files::raise();
    // Linux: X11 windows (through Xwayland) in a Wayland session, while this is the only thread.
    #[cfg(target_os = "linux")]
    linux_gtk::prefer_x11();
    // `trek plugin …` is the plugins CLI: it does its work on the plugins folder and exits, with
    // no window (`trek_core::plugins::cli`).
    if let Some(code) = trek_core::plugins::cli::from_args() {
        std::process::exit(code);
    }
    // A capture run is signed out of the user's accounts before anything else starts.
    #[cfg(feature = "shots")]
    shots::isolate_accounts();
    perf::start();
    logging::init();
    match open_files {
        Ok(limit) => tracing::info!("open files: {limit}"),
        Err(e) => tracing::warn!("open files: the limit stays as it was: {e}"),
    }
    // What fills it, should anything, is named in the log while it still can be.
    trek_core::runtime().spawn(async {
        let mut watch = trek_core::open_files::Watch::default();
        loop {
            tokio::time::sleep(trek_core::open_files::Watch::EVERY).await;
            watch.look();
            // Sign-ins the Keychain took none of while nothing could be opened.
            let _ = tokio::task::spawn_blocking(trek_core::settings::secrets::save_unsaved).await;
        }
    });
    // Sentry, with the user's yes: after the log, so its panic hook goes first.
    trek_telemetry::crashes::start(&trek_core::paths::data_dir(), &logging::log_dir());
    // Dictation keeps a speech model of its own on Windows and Linux: `dictation/` in the local data
    // folder, which on Windows a roaming profile doesn't carry between PCs (it downloads again
    // wherever it's needed).
    dictate::keep_data_in(trek_core::paths::local_data_dir);

    // On Windows, one Trek per data folder: a second launch hands its links and paths to the
    // running one and exits (macOS does this itself, through `on_open_urls` and `on_reopen`).
    let single_instance::Primary {
        lock,
        forwarded,
        own,
    } = match single_instance::claim() {
        single_instance::Claim::Primary(primary) => primary,
        single_instance::Claim::Forwarded => std::process::exit(0),
        single_instance::Claim::Failed(why) => {
            single_instance::tell(&why);
            std::process::exit(1)
        }
    };
    perf::phase("claim");
    // This Trek is the one for its folder: back from an update, its painting is begun now.
    come_back::look_ahead();

    // `trek://` links (editors, browsers) arrive as bare strings with no App context;
    // they wait on a channel until the app's update loop picks them up.
    let (links_tx, links_rx) = async_channel::unbounded::<String>();
    let forwarded_links = links_tx.clone();
    let app = gpui_kit::application().with_assets(assets::Assets);
    perf::phase("platform");
    #[cfg(target_os = "macos")]
    if std::env::var_os("TREK_SHOT_DIR").is_some() || std::env::var_os("TREK_BACKGROUND").is_some()
    {
        // Capture and test runs are invisible: no Dock tile, no recent-apps entry.
        if let Some(mtm) = objc2::MainThreadMarker::new() {
            objc2_app_kit::NSApplication::sharedApplication(mtm)
                .setActivationPolicy(objc2_app_kit::NSApplicationActivationPolicy::Accessory);
        }
    }
    // A test run's own display (`TREK_TEST_DISPLAY=1`), there before any window opens.
    #[cfg(all(feature = "shots", target_os = "macos"))]
    test_display::start();
    app.on_open_urls(move |urls| {
        for url in urls {
            let _ = links_tx.try_send(url);
        }
    });
    // Clicking the Dock icon with every window closed brings the main window back.
    app.on_reopen(|cx| {
        if cx.has_global::<workspace::GlobalWorkspace>() {
            root::show_main(workspace::workspace_global(cx), cx);
        }
    });
    app.run(|cx| {
        perf::phase("run");
        // While Trek is being tried out, a call to the Keychain on this thread is an error in the
        // log (`trek_core::keychain::watch`).
        #[cfg(debug_assertions)]
        trek_core::keychain::watch::window_thread(
            || true,
            trek_core::keychain::watch::Caught::Logged,
        );
        #[cfg(target_os = "macos")]
        if std::env::var_os("TREK_SHOT_DIR").is_some()
            || std::env::var_os("TREK_BACKGROUND").is_some()
        {
            if let Some(mtm) = objc2::MainThreadMarker::new() {
                objc2_app_kit::NSApplication::sharedApplication(mtm)
                    .setActivationPolicy(objc2_app_kit::NSApplicationActivationPolicy::Accessory);
            }
            cx.defer(|_| {
                if let Some(mtm) = objc2::MainThreadMarker::new() {
                    objc2_app_kit::NSApplication::sharedApplication(mtm).setActivationPolicy(
                        objc2_app_kit::NSApplicationActivationPolicy::Accessory,
                    );
                }
            });
        }
        // Windows toasts need an identity (the AppUserModelID) set before any window opens.
        #[cfg(windows)]
        cx.set_app_identity(winsys::APP_ID, winsys::APP_NAME);
        gpui_kit::init(cx);
        languages::register_highlights();
        perf::phase("kit");
        // The families the theme names must be known before it's applied and anything is laid out.
        fonts::register(cx);
        perf::phase("fonts");
        toast::init(cx);
        let _ = ThemeRegistry::global_mut(cx).load_themes_from_str(&assets::theme_json());

        // Trek's defaults; the user's own changes replace them once the settings are read
        // (`system::sync`, `keys::rebind`).
        cx.bind_keys(keys::trek_bindings());
        app_actions(cx);
        // Before anything else's quit hook: what they do on the way out (saving every thread,
        // installing an update) may hold the main thread, and that's no freeze.
        cx.on_app_quit(|cx| {
            logging::freeze::stop();
            // Linux's speech server would read an answer on after Trek has gone.
            trek_core::speech::speaker().stop();
            // An orderly exit ends Sentry's session as one (a crash has ended it already).
            trek_telemetry::crashes::finish();
            // Today's counts go while the rest of the quit is done.
            privacy::quitting(cx);
            async {}
        })
        .detach();
        // macOS has the system's menu bar; Windows and Linux have none (the commands are in the
        // palette, the settings, the context menus and the shortcuts), and no Dock to keep the app
        // up with its main window closed.
        cx.set_menus(menus());
        if !cfg!(target_os = "macos") {
            root::quit_with_main_window(cx);
        }

        // A capture run must never reach the user's data or accounts: TREK_SHOT_DIR isolates the
        // process (all storage under TREK_DATA_DIR, no Keychain, only the mock agent can start).
        #[cfg(feature = "shots")]
        if std::env::var_os("TREK_SHOT_DIR").is_some() {
            let dir = std::env::var_os("TREK_DATA_DIR")
                .map(std::path::PathBuf::from)
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or_else(|| {
                    std::env::temp_dir().join(format!("trek-shots-{}", std::process::id()))
                });
            trek_core::paths::isolate(dir);
            // Recording with the agents installed here (`trek-dev start --real-agents`): they're
            // found and run on the user's accounts; the rest stays isolated.
            if real_agents_asked(std::env::var_os("TREK_REAL_AGENTS").as_deref()) {
                trek_core::paths::allow_real_agents();
                tracing::warn!("isolated run with the real agents: turns use the user's accounts");
            }
        }
        if let Some(lock) = lock {
            workspace::keep_data_folder_lock(trek_core::paths::data_dir(), lock);
        }
        // Windows has no bundle to say which app opens `trek://`: Trek says so itself.
        #[cfg(windows)]
        winsys::register_trek_protocol();
        perf::phase("app");
        let ws = workspace::init(cx);
        perf::phase("workspace");
        ws.update(cx, |ws, cx| ws.hear_deep_links(links_rx, cx));
        // Linux: GTK, for the tray icon and the web views, running from here on.
        #[cfg(target_os = "linux")]
        linux_gtk::ready(cx);
        tray::init(ws.clone(), cx);
        // The Trek theme the settings name, before the kit's theme goes up from it.
        themes::init(&ws, cx);
        // Plugins after themes: the themes they bring join the list.
        plugins::init(&ws, cx);
        let theme = ws.read(cx).settings.appearance.theme;
        apply_theme(theme, None, cx);
        system::init(ws.clone(), cx);

        // TREK_BACKGROUND=1 opens the windows behind other apps' windows, without making Trek active
        // or taking keyboard focus: a relaunch after an update that happened while Trek was in the
        // background, or screenshots, measurements and automation while someone keeps working in
        // another app.
        let background = std::env::var("TREK_BACKGROUND").is_ok_and(|v| v == "1");
        root::init(ws.clone(), cx);
        if let Err(why) = root::open_main(ws.clone(), !background, cx) {
            single_instance::no_window(&why);
        }
        perf::phase("window");
        // After an update: the panel, and the threads that had windows of their own.
        come_back::finish(&ws, !background, cx);
        // After the main window: the card asking about usage data goes up in it.
        privacy::start(&ws, cx);
        bots::runs_on::ask(&ws, cx);
        single_instance::hear(forwarded, own, ws.clone(), forwarded_links, cx);
        #[cfg(feature = "shots")]
        shots::init(ws.clone(), cx);
        #[cfg(all(feature = "shots", target_os = "macos"))]
        test_display::watch(cx);
        // TREK_OPEN_THREAD_WINDOW=<thread id> also opens that thread in a window of its own, for
        // design review of thread windows; `mock`, the thread TREK_MOCK_PROMPT just started.
        if let Ok(id) = std::env::var("TREK_OPEN_THREAD_WINDOW") {
            let id = match (id.trim(), &ws.read(cx).route) {
                ("mock", workspace::Route::Thread(started)) => started.clone(),
                (id, _) => id.to_string(),
            };
            thread_window::open_with_focus(ws, &id, !background, cx);
        }
        if !background {
            cx.activate(true);
        }
        // Last, once the app is up: a slow launch isn't a freeze.
        watch_for_freezes(cx);
    });
}

/// A main thread that stops making progress is logged, with its stacks on a Mac
/// (`logging::freeze`). The Mac watches its run loop; elsewhere the main thread is asked to
/// answer through GPUI's own way of running work there.
#[cfg_attr(target_os = "macos", allow(unused_variables))]
fn watch_for_freezes(cx: &mut App) {
    #[cfg(target_os = "macos")]
    logging::freeze::watch_run_loop();
    #[cfg(not(target_os = "macos"))]
    {
        let (asks, asked) = async_channel::bounded::<()>(1);
        cx.foreground_executor()
            .spawn(async move {
                while asked.recv().await.is_ok() {
                    logging::freeze::answer();
                }
            })
            .detach();
        logging::freeze::watch_asking(move || {
            let _ = asks.try_send(());
        });
    }
}

/// Actions the app handles itself. Windows handle the rest of these; with none open, the menu and
/// shortcuts reopen the main window.
pub fn app_actions(cx: &mut App) {
    cx.on_action(|_: &Quit, cx| root::quit(cx));
    cx.on_action(|_: &HideApp, cx| cx.hide());
    cx.on_action(|_: &NewThread, cx| in_main(cx, |ws, cx| ws.new_thread(cx)));
    cx.on_action(|_: &OpenFolder, cx| in_main(cx, |ws, cx| ws.open_folder(cx)));
    cx.on_action(|_: &OpenSettings, cx| {
        in_main(cx, |ws, cx| {
            ws.navigate(
                workspace::Route::Settings(workspace::SettingsPage::General),
                cx,
            )
        })
    });
    cx.on_action(|_: &About, cx| {
        in_main(cx, |ws, cx| {
            ws.navigate(
                workspace::Route::Settings(workspace::SettingsPage::About),
                cx,
            )
        })
    });
    cx.on_action(|_: &OpenPalette, cx| root::show_palette(workspace::workspace_global(cx), cx));
    cx.on_action(|_: &OpenBasecamp, cx| {
        in_main(cx, |ws, cx| ws.navigate(workspace::Route::Basecamp, cx))
    });
    cx.on_action(|_: &OpenNotes, cx| {
        in_main(cx, |ws, cx| ws.navigate(workspace::Route::Notes, cx))
    });
    cx.on_action(|_: &OpenStudy, cx| {
        in_main(cx, |ws, cx| ws.navigate(workspace::Route::Study, cx))
    });
    cx.on_action(|_: &SendFeedback, cx| feedback::open_in_main(cx));
    zoom::register(cx);
    cx.on_action(|_: &NextNeedsYou, cx| root::jump_to_needs_you(cx));
    cx.on_action(|_: &BackToLastPrompt, cx| root::jump_to_last_prompt(cx));
    cx.on_action(|_: &SwitchMode, cx| in_main(cx, |ws, cx| ws.toggle_ide(cx)));
    cx.on_action(|_: &CheckForUpdates, cx| {
        in_main(cx, |ws, cx| {
            ws.check_for_updates(true, cx);
            ws.navigate(
                workspace::Route::Settings(workspace::SettingsPage::Updates),
                cx,
            )
        })
    });
}

/// Whether a capture run's `TREK_REAL_AGENTS` asks for the agents installed here: only "1" does.
#[cfg(any(test, feature = "shots"))]
fn real_agents_asked(value: Option<&std::ffi::OsStr>) -> bool {
    value.is_some_and(|v| v == "1")
}

/// Act on the workspace, then bring the main window forward (reopening it if it was closed).
fn in_main(
    cx: &mut App,
    f: impl FnOnce(&mut workspace::Workspace, &mut Context<workspace::Workspace>),
) {
    workspace::workspace_global(cx).update(cx, |ws, cx| {
        f(ws, cx);
        cx.emit(workspace::WorkspaceEvent::ActivateMain);
    });
}

#[cfg(test)]
mod tests {
    /// macOS lists open windows in the menu marked as the Window menu, whatever it's called in
    /// the language shown.
    #[test]
    fn one_menu_is_the_window_menu_in_any_language() {
        trek_i18n::test::preview(true);
        for code in ["en", "ja"] {
            trek_i18n::set(trek_i18n::by_code(code).unwrap());
            let marked: Vec<_> = super::menus()
                .into_iter()
                .filter(|m| m.window_menu)
                .map(|m| m.name.to_string())
                .collect();
            assert_eq!(marked, vec![trek_i18n::t!("menu-window")], "{code}");
        }
        assert_ne!(
            trek_i18n::t!("menu-window"),
            "Window",
            "Japanese names it otherwise"
        );
        trek_i18n::set(trek_i18n::english());
        trek_i18n::test::preview(false);
    }

    #[test]
    fn only_trek_real_agents_1_asks_a_capture_run_for_the_real_agents() {
        use std::ffi::OsStr;
        assert!(super::real_agents_asked(Some(OsStr::new("1"))));
        for no in [None, Some(""), Some("0"), Some("yes"), Some("true")] {
            assert!(!super::real_agents_asked(no.map(OsStr::new)), "{no:?}");
        }
    }
}
