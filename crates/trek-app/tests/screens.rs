//! Screens and controls end to end: first-run onboarding, every settings page in both themes,
//! the ⌘K palette from the keyboard, pasting an image, project actions and image icons.

mod common;

use common::runs;
use common::{Trek, launch, mock, new_project, open, populate, run, store_items, transcript};
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{AppContext as _, ClipboardItem, TestAppContext, px, size};
use std::path::{Path, PathBuf};
use std::time::Duration;
use trek_agents::AgentEvent;
use trek_app::onboarding::Step;
use trek_app::workspace::{PanelTool, Route, SettingsPage};
use trek_core::settings::{ProjectAction, Settings, ThemeChoice};
use trek_core::store::{Item, Store};
use trek_core::{AgentId, HandHolding, RunState};

fn theme(cx: &mut TestAppContext, choice: ThemeChoice) {
    cx.update(|cx| trek_app::apply_theme(choice, None, cx));
}

/// A small real PNG.
fn png() -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut enc = png::Encoder::new(&mut bytes, 4, 4);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut w = enc.write_header().expect("header");
    w.write_image_data(&[200u8; 4 * 4 * 4]).expect("pixels");
    drop(w);
    bytes
}

/// Wait in real time for something other threads finish (saving a pasted image).
fn until(cx: &mut TestAppContext, what: &str, f: impl Fn(&mut TestAppContext) -> bool) {
    for _ in 0..2000 {
        cx.run_until_parked();
        if f(cx) {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("timed out waiting for {what}");
}

/// Default settings, as on a machine that has never run Trek, with nothing read from its agents.
fn first_run_settings() -> Settings {
    let mut s = Settings::default();
    s.general.default_agent = mock().key();
    s.updates.auto_check = false;
    s.import.claude_code = false;
    s.import.codex = false;
    s.import.opencode = false;
    s.notifications.menu_bar_icon = false;
    s
}

fn launch_with(cx: &mut TestAppContext, s: Settings) -> Trek {
    let (ws, root, window) = launch(cx, Store::in_memory().expect("store"), s);
    let trek = Trek {
        ws,
        root,
        window,
        project: PathBuf::new(),
    };
    trek.render(cx);
    trek
}

/// Clicks while a step animates in are ignored, so each waits that out.
fn click_after_settling(trek: &Trek, cx: &mut TestAppContext, id: &'static str) {
    std::thread::sleep(Duration::from_millis(220));
    trek.click(cx, id);
    trek.render(cx);
}

/// Windows starts opaque, but Appearance offers glass and art behind the whole window there too.
#[test]
fn appearance_offers_glass_and_window_wide_art() {
    run(async |cx| {
        let trek = common::open_with(cx, |s| {
            s.appearance.background = Some("builtin:dawn".into());
        });
        trek.update(cx, |ws, cx| {
            ws.navigate(Route::Settings(SettingsPage::Appearance), cx)
        });
        trek.render(cx);
        // Found, not `visible`: these sit below the fold of the settings page's scroll.
        let (frost, everywhere, dim) = trek.window(cx, |window, _| {
            (
                window.try_find("glass-frost").is_some(),
                window.try_find(("bg-place", 1usize)).is_some(),
                window.try_find(("bg-dim", 0usize)).is_some(),
            )
        });
        assert!(frost);
        assert!(everywhere);
        assert!(dim);
    });
}

#[test]
fn first_run_onboarding_from_an_empty_data_folder() {
    run(async |cx| {
        // Nothing saved yet: default settings, an empty database, no projects.
        let trek = launch_with(cx, first_run_settings());
        assert_eq!(trek.read(cx, |ws, _| ws.route.clone()), Route::Onboarding);
        assert!(trek.visible(cx, "ob-welcome"), "the intro first");
        assert!(trek.visible(cx, "ob-start"));
        assert!(!trek.visible(cx, "ob-back"), "nothing to go back to");

        // "Set up first" walks the steps ("Get started" goes straight to a thread).
        click_after_settling(&trek, cx, "ob-setup-first");
        assert!(
            trek.visible(cx, "ob-progress-appearance"),
            "steps with their progress"
        );
        // Windows starts opaque, with glass to turn on in Settings.
        assert_eq!(trek.visible(cx, "ob-glass"), !cfg!(windows));
        assert_eq!(
            trek.window(cx, |window, _| window.try_find("ob-frost").is_some()),
            !cfg!(windows)
        );
        // Quit here and the next launch picks up on this step.
        let saved = Settings::load();
        assert_eq!(saved.onboarding.step.as_deref(), Some("appearance"));
        assert!(saved.onboarding.due());

        // Through every step to Approvals, whatever the platform shows between.
        for _ in 0..8 {
            if trek.visible(cx, "ob-hh-Supervised") {
                break;
            }
            click_after_settling(&trek, cx, "ob-next");
        }
        trek.click(cx, "ob-hh-Supervised");
        assert_eq!(
            trek.read(cx, |ws, _| ws.draft_prefs.hand_holding),
            HandHolding::Supervised
        );
        theme(cx, ThemeChoice::Paper);
        trek.render(cx);
        click_after_settling(&trek, cx, "ob-next"); // phone
        assert!(trek.visible(cx, "ob-phone-on"));
        click_after_settling(&trek, cx, "ob-next"); // finish: there are no projects, so one is picked
        assert!(trek.visible(cx, "ob-summary-approvals"));
        let folder = new_project("first");
        trek.click(cx, "ob-open-folder");
        let picked = folder.clone();
        cx.simulate_path_prompt_response(move |_| Some(vec![picked]));
        cx.run_until_parked();
        assert!(trek.read(cx, |ws, _| {
            ws.settings
                .user_projects
                .contains(&folder.display().to_string())
        }));
        assert!(trek.read(cx, |ws, _| ws.projects.iter().any(|p| p.path == folder)));
        trek.render(cx);
        trek.click(cx, "ob-next"); // Start a thread
        trek.render(cx);
        let s = trek.read(cx, |ws, _| ws.settings.clone());
        assert!(s.onboarding.completed && !s.onboarding.due());
        assert_eq!(s.onboarding.step, None);
        assert_eq!(s.general.hand_holding, HandHolding::Supervised);
        assert_eq!(
            trek.read(cx, |ws, _| ws.route.clone()),
            Route::Draft {
                project: Some(folder.clone())
            }
        );
        // Saved (in this test's own folder), so the next launch doesn't onboard again.
        let saved = Settings::load();
        assert!(saved.onboarding.completed && !saved.onboarding.due());
        assert_eq!(saved.general.hand_holding, HandHolding::Supervised);
        assert!(
            saved.user_projects.contains(&folder.display().to_string()),
            "{:?}",
            saved.user_projects
        );
    });
}

#[test]
fn onboarding_resumes_on_the_step_it_was_left_on() {
    run(async |cx| {
        let mut s = first_run_settings();
        s.onboarding.step = Some("providers".into());
        let trek = launch_with(cx, s);
        assert_eq!(trek.read(cx, |ws, _| ws.route.clone()), Route::Onboarding);
        assert!(!trek.visible(cx, "ob-welcome"), "not from the start");
        assert!(trek.visible(cx, "ob-key-openrouter"), "back on API keys");
        assert!(
            !trek.visible(cx, "ob-key-groq"),
            "the rest wait behind More"
        );
        // Tall enough for every provider's row (taller on Windows), as the body scrolls.
        cx.simulate_window_resize(
            trek.window,
            gpui_kit::size(gpui_kit::px(1280.), gpui_kit::px(1600.)),
        );
        trek.click(cx, "ob-keys-more");
        trek.render(cx);
        assert!(trek.visible(cx, "ob-key-groq"));
        cx.simulate_window_resize(
            trek.window,
            gpui_kit::size(gpui_kit::px(1280.), gpui_kit::px(820.)),
        );
        trek.render(cx);
        // Back goes to the step before; the progress goes anywhere.
        click_after_settling(&trek, cx, "ob-back");
        assert!(trek.visible(cx, "ob-rescan"), "the agents step");
        click_after_settling(&trek, cx, "ob-progress-local-models");
        assert!(
            trek.visible(cx, "ob-local-ollama"),
            "each model server, running or not"
        );
    });
}

#[test]
fn someone_set_up_before_sees_the_new_onboarding_once_and_can_skip_it() {
    run(async |cx| {
        // Set up with an older Trek: onboarding done, but before versions were kept.
        let mut s = common::settings();
        s.onboarding = Default::default();
        s.onboarding.completed = true;
        let trek = launch_with(cx, s);
        assert_eq!(trek.read(cx, |ws, _| ws.route.clone()), Route::Onboarding);
        click_after_settling(&trek, cx, "ob-setup-first");
        // Skip setup from any step finishes it: not shown at the next launch.
        trek.click(cx, "ob-skip");
        trek.render(cx);
        assert!(matches!(
            trek.read(cx, |ws, _| ws.route.clone()),
            Route::Draft { .. }
        ));
        let saved = Settings::load();
        assert!(!saved.onboarding.due());
        assert_eq!(
            saved.onboarding.version,
            trek_core::settings::ONBOARDING_VERSION
        );

        // Settings › General leads back to it, from the start; nothing is reset.
        trek.update(cx, |ws, cx| {
            ws.navigate(Route::Settings(SettingsPage::General), cx)
        });
        trek.render(cx);
        assert!(
            trek.window(cx, |window, _| window.try_find("show-setup").is_some()),
            "General has Go through setup again"
        );
        // What Get Set Up's "Go step by step" does.
        trek.update(cx, |ws, cx| ws.open_onboarding(None, cx));
        trek.render(cx);
        assert_eq!(trek.read(cx, |ws, _| ws.route.clone()), Route::Onboarding);
        assert!(trek.visible(cx, "ob-welcome"));
        assert!(!trek.read(cx, |ws, _| ws.settings.onboarding.due()));
        // And from any step (the command palette and the verify driver use this too).
        trek.update(cx, |ws, cx| {
            ws.open_onboarding(Some(trek_app::onboarding::Step::Phone), cx)
        });
        trek.render(cx);
        assert!(trek.visible(cx, "ob-phone-on"));
    });
}

/// The way from a first launch to a first answer: Get started is one click to a thread whose
/// composer is ready, on the best agent here; the message goes and is answered. The rest of setup
/// waits on a checklist, not in the way.
#[test]
fn get_started_is_one_click_to_a_ready_composer_and_a_first_answer() {
    run(async |cx| {
        let trek = launch_with(cx, first_run_settings());
        assert_eq!(trek.read(cx, |ws, _| ws.route.clone()), Route::Onboarding);
        click_after_settling(&trek, cx, "ob-start");
        trek.render(cx);
        assert!(matches!(
            trek.read(cx, |ws, _| ws.route.clone()),
            Route::Draft { .. }
        ));
        let s = Settings::load();
        assert!(s.onboarding.completed && !s.onboarding.due());
        assert_eq!(
            s.general.default_agent,
            mock().key(),
            "the agent that's ready"
        );
        assert!(trek.visible(cx, "model-pill"), "the composer, ready");
        assert!(
            !trek.visible(cx, "connect-agent"),
            "an agent is ready: nothing to set up"
        );
        assert!(
            !trek.visible(cx, "permission-ask"),
            "nothing asked at launch"
        );
        assert!(trek_app::permissions::fake::prompted().is_empty());

        // A first answer: type, send.
        let id = trek.send(cx, "hello");
        trek.wait_done(cx, &id, RunState::Idle).await;
        assert!(
            trek.items(cx, &id)
                .iter()
                .any(|i| matches!(i, Item::Assistant { text } if !text.is_empty())),
            "answered"
        );
    });
}

/// The rest of setup is a checklist: a card under the new-thread composer and Settings › Get Set
/// Up, whose items each open their step alone, Done back to it. They go together, for good, with
/// the card's × (or the page's Finish setup).
#[test]
fn the_rest_of_setup_is_a_checklist_not_a_gate() {
    run(async |cx| {
        let trek = launch_with(cx, first_run_settings());
        click_after_settling(&trek, cx, "ob-start");
        trek.render(cx);
        assert!(trek.visible(cx, "setup-card"));
        trek.click(cx, "setup-card-list");
        trek.render(cx);
        assert_eq!(
            trek.read(cx, |ws, _| ws.route.clone()),
            Route::Settings(SettingsPage::GetSetUp)
        );
        assert!(trek.visible(cx, "setup-done-agents"), "the mock is ready");
        assert!(!trek.visible(cx, "setup-done-appearance"));
        trek.click(cx, "setup-item-appearance");
        trek.render(cx);
        assert_eq!(trek.read(cx, |ws, _| ws.route.clone()), Route::Onboarding);
        assert!(trek.visible(cx, "ob-glass") || cfg!(windows));
        assert!(
            !trek.visible(cx, "ob-progress-appearance"),
            "one step, no walk"
        );
        assert!(!trek.visible(cx, "ob-back"));
        click_after_settling(&trek, cx, "ob-next"); // Done
        trek.render(cx);
        assert_eq!(
            trek.read(cx, |ws, _| ws.route.clone()),
            Route::Settings(SettingsPage::GetSetUp)
        );
        assert!(trek.visible(cx, "setup-done-appearance"), "ticked off");
        assert!(Settings::load().onboarding.has_kept("appearance"));

        // The card goes for good.
        trek.update(cx, |ws, cx| ws.new_thread(cx));
        trek.render(cx);
        trek.click(cx, "setup-card-dismiss");
        trek.render(cx);
        assert!(!trek.visible(cx, "setup-card"));
        assert!(Settings::load().onboarding.setup_over);
        assert!(
            !trek.read(cx, |ws, _| trek_app::settings_view::pages(ws)
                .any(|p| p == SettingsPage::GetSetUp)),
            "and so does the page"
        );
    });
}

/// The card names one step and opens that step itself. Opened and left, it isn't counted, and isn't
/// suggested again; Done counts it, whatever was chosen, and comes back to the new thread. The
/// list in Settings says the same.
#[test]
fn the_setup_card_opens_the_next_step_and_only_done_counts_it() {
    run(async |cx| {
        let trek = launch_with(cx, first_run_settings());
        click_after_settling(&trek, cx, "ob-start");
        trek.render(cx);
        let draft = trek.read(cx, |ws, _| ws.route.clone());
        assert!(matches!(draft, Route::Draft { .. }));
        let counted = |trek: &Trek, cx: &TestAppContext| {
            trek.read(cx, |ws, _| {
                let items = trek_app::setup::checklist_here(ws);
                let next = trek_app::setup::next_up(&items).map(|i| i.step);
                (items.iter().filter(|i| i.done).count(), next)
            })
        };
        let (start, next) = counted(&trek, cx);
        assert_eq!(next, Some(Step::Approvals));
        trek.click(cx, "setup-card-open");
        trek.render(cx);
        assert!(trek.visible(cx, "ob-hh-Supervised"), "the step itself");

        // Away from it without Done.
        trek.update(cx, |ws, cx| ws.navigate(draft.clone(), cx));
        trek.render(cx);
        assert_eq!(counted(&trek, cx), (start, Some(Step::Phone)));
        assert!(!Settings::load().onboarding.has_kept("approvals"));
        assert!(Settings::load().onboarding.has_looked_at("approvals"));
        trek.update(cx, |ws, cx| ws.open_settings(SettingsPage::GetSetUp, cx));
        trek.render(cx);
        assert!(!trek.visible(cx, "setup-done-approvals"));
        trek.update(cx, |ws, cx| ws.navigate(draft.clone(), cx));
        trek.render(cx);

        // The next one, left as it is and settled: counted, and back on the same new thread.
        trek.click(cx, "setup-card-open");
        trek.render(cx);
        assert!(trek.visible(cx, "ob-phone-on"));
        click_after_settling(&trek, cx, "ob-next");
        trek.render(cx);
        assert_eq!(trek.read(cx, |ws, _| ws.route.clone()), draft);
        let (done, next) = counted(&trek, cx);
        assert_eq!(done, start + 1);
        assert_ne!(next, Some(Step::Phone));

        // Every step left was opened: the card has nothing to suggest, the list still has them.
        trek.update(cx, |ws, cx| {
            for s in Step::ALL {
                ws.looked_at_setup_step(s.key(), cx);
            }
            cx.notify();
        });
        trek.render(cx);
        assert!(!trek.visible(cx, "setup-card"));
        assert!(trek.read(cx, |ws, _| ws.setup_left()));
        trek.update(cx, |ws, cx| ws.open_settings(SettingsPage::GetSetUp, cx));
        trek.render(cx);
        assert!(!trek.visible(cx, "setup-done-approvals"));
        assert!(trek.visible(cx, "setup-done-phone"));

        // An access level chosen anywhere counts, and going back to the first one is a choice too.
        let access = |trek: &Trek, cx: &mut TestAppContext, h: HandHolding| {
            trek.update(cx, |ws, cx| {
                ws.settings.general.hand_holding = h;
                ws.open_settings(SettingsPage::General, cx);
                ws.open_settings(SettingsPage::GetSetUp, cx);
            });
            trek.render(cx);
        };
        access(&trek, cx, HandHolding::Supervised);
        assert!(trek.visible(cx, "setup-done-approvals"));
        access(&trek, cx, HandHolding::default());
        assert!(trek.visible(cx, "setup-done-approvals"));
    });
}

/// "Set up first" counts each step Continue leaves, and not the one it was skipped on.
#[test]
fn continue_counts_a_step_and_skipping_setup_does_not() {
    run(async |cx| {
        let trek = launch_with(cx, first_run_settings());
        click_after_settling(&trek, cx, "ob-setup-first");
        click_after_settling(&trek, cx, "ob-next");
        let saved = Settings::load().onboarding;
        assert!(saved.has_kept("appearance"));
        assert!(saved.has_looked_at("agents") && !saved.has_kept("agents"));
        click_after_settling(&trek, cx, "ob-next");
        click_after_settling(&trek, cx, "ob-skip");
        let saved = Settings::load().onboarding;
        assert!(saved.completed);
        assert!(saved.has_looked_at("providers") && !saved.has_kept("providers"));
    });
}

/// Setup that was finished or put away before steps had to be settled stays away, and what was
/// ticked then is still ticked.
#[test]
fn setup_finished_before_does_not_come_back() {
    run(async |cx| {
        let opened = |keys: &[Step]| {
            let mut s = first_run_settings();
            s.onboarding.finish();
            s.onboarding.kept = keys.iter().map(|k| k.key().to_string()).collect();
            s
        };
        // Every step opened, the list never put away.
        let trek = launch_with(cx, opened(&Step::ALL));
        trek.update(cx, |ws, cx| ws.new_thread(cx));
        trek.render(cx);
        assert!(!trek.visible(cx, "setup-card"));
        assert!(!trek.read(cx, |ws, _| ws.setup_left()));
        assert!(trek.read(cx, |ws, _| ws.settings.onboarding.setup_over));
    });
}

/// Get Set Up is in Settings' list and the palette only while something's left on it. It goes once
/// the user presses Finish setup, or leaves it with everything ticked; a step that comes undone
/// doesn't bring it back; and General opens it again.
#[test]
fn get_set_up_leaves_when_its_over_and_general_opens_it_again() {
    run(async |cx| {
        let listed = |trek: &Trek, cx: &mut TestAppContext| {
            let page = SettingsPage::GetSetUp;
            let nav = trek.read(cx, |ws, _| {
                trek_app::settings_view::pages(ws).any(|p| p == page)
            });
            trek.update(cx, |ws, cx| ws.open_settings(SettingsPage::General, cx));
            trek.render(cx);
            assert_eq!(
                trek.visible(cx, "Get Set Up"),
                nav,
                "the list draws what it says"
            );
            nav
        };
        let trek = launch_with(cx, first_run_settings());
        click_after_settling(&trek, cx, "ob-start");
        assert!(listed(&trek, cx), "things are left to do");
        trek.update(cx, |ws, cx| ws.open_settings(SettingsPage::GetSetUp, cx));
        trek.render(cx);
        trek.click(cx, "setup-finish");
        trek.render(cx);
        assert_eq!(
            trek.read(cx, |ws, _| ws.route.clone()),
            Route::Settings(SettingsPage::General),
            "put away, its page isn't left standing"
        );
        assert!(!listed(&trek, cx));
        assert!(Settings::load().onboarding.setup_over);
        trek.update(cx, |ws, cx| ws.new_thread(cx));
        trek.render(cx);
        assert!(!trek.visible(cx, "setup-card"), "the card goes with it");
        // Still there for whoever wants it, from General.
        cx.simulate_window_resize(
            trek.window,
            gpui_kit::size(gpui_kit::px(1280.), gpui_kit::px(3600.)),
        );
        trek.update(cx, |ws, cx| ws.open_settings(SettingsPage::General, cx));
        trek.render(cx);
        trek.click(cx, "show-setup");
        trek.render(cx);
        assert_eq!(
            trek.read(cx, |ws, _| ws.route.clone()),
            Route::Settings(SettingsPage::GetSetUp)
        );
        assert!(trek.visible(cx, "setup-item-appearance"));
        assert!(
            !trek.visible(cx, "setup-finish"),
            "nothing to finish a second time"
        );

        // Everything done: it stays while it's read, then goes by itself.
        trek.update(cx, |ws, _| {
            ws.settings.onboarding.setup_over = false;
            let all = trek_app::setup::checklist_here(ws);
            ws.settings.onboarding.kept = all.iter().map(|i| i.step.key().to_string()).collect();
        });
        let left = trek.read(cx, |ws, _| {
            trek_app::setup::checklist_here(ws)
                .iter()
                .filter(|i| !i.done)
                .map(|i| i.step.key())
                .collect::<Vec<_>>()
        });
        assert!(left.is_empty(), "{left:?}");
        assert!(!listed(&trek, cx), "all done, so it isn't offered");
        assert!(trek.read(cx, |ws, _| ws.settings.onboarding.setup_over));
        // No agent ready any more: the new-thread screen has a card for that, and this stays away.
        trek.update(cx, |ws, _| {
            ws.mock_agent = false;
            ws.agents.clear();
        });
        assert!(!listed(&trek, cx));
        assert!(trek.read(cx, |ws, _| ws.needs_an_agent()));
    });
}

/// With no agent ready, the new-thread screen offers the ways to start in plain words (a Claude
/// plan, a ChatGPT plan, or free), each set up in place (no terminal), and the other ways one
/// click further. Tests never run an installer or a sign-in: the panel walks its stages and the
/// agent that's ready at the end is picked.
#[test]
fn with_no_agent_the_new_thread_screen_sets_one_up_without_a_terminal() {
    run(async |cx| {
        let trek = open(cx);
        trek.update(cx, |ws, cx| {
            ws.mock_agent = false;
            ws.agents.clear();
            ws.new_thread(cx);
        });
        trek.render(cx);
        assert!(trek.read(cx, |ws, _| ws.needs_an_agent()));
        assert!(trek.visible(cx, "connect-agent"));
        for go in ["connect-claude-go", "connect-chatgpt-go", "connect-free-go"] {
            assert!(trek.visible(cx, go), "{go}");
        }
        // The words people may not know wait behind "Other ways".
        assert!(!trek.visible(cx, "connect-keys") && !trek.visible(cx, "connect-local"));
        trek.click(cx, "connect-claude-go");
        trek.render(cx);
        assert!(matches!(
            trek.read(cx, |ws, _| ws.connect.clone().map(|c| (c.agent, c.stage))),
            Some((AgentId::ClaudeCode, trek_app::setup::Stage::Installing))
        ));
        assert!(trek.visible(cx, "connect-cancel"));
        assert!(!trek.visible(cx, "terminal-dock-title"), "no terminal");
        // Cancel puts it back as it was.
        trek.click(cx, "connect-cancel");
        trek.render(cx);
        assert!(trek.read(cx, |ws, _| ws.connect.is_none()));
        assert!(trek.visible(cx, "connect-claude-go"));
        // OpenRouter's free models are among the other ways: its sign-in is in the browser, with
        // nothing to install.
        trek.click(cx, "connect-others");
        trek.render(cx);
        trek.click(cx, "connect-openrouter");
        trek.render(cx);
        assert!(matches!(
            trek.read(cx, |ws, _| ws.connect.clone().map(|c| (c.agent, c.stage))),
            Some((a, trek_app::setup::Stage::SigningIn)) if a == trek_app::setup::openrouter_agent()
        ));
        trek.click(cx, "connect-cancel");
        trek.render(cx);
        // The API key way goes to its part of Models.
        assert!(trek.visible(cx, "connect-keys") && trek.visible(cx, "connect-local"));
        trek.click(cx, "connect-keys");
        trek.render(cx);
        assert_eq!(
            trek.read(cx, |ws, _| ws.route.clone()),
            Route::Settings(SettingsPage::Models)
        );
        // Through to the end. Once it's installed, the sign-in (which opens the browser) waits to
        // be pressed; then an agent is ready, the panel gone, the agent picked.
        trek.update(cx, |ws, cx| ws.new_thread(cx));
        trek.render(cx);
        trek.click(cx, "connect-claude-go");
        cx.executor().advance_clock(Duration::from_secs(5));
        trek.render(cx);
        assert!(matches!(
            trek.read(cx, |ws, _| ws
                .connect
                .clone()
                .map(|c| (c.stage, c.installed))),
            Some((trek_app::setup::Stage::ToSignIn, true))
        ));
        assert!(trek.visible(cx, "start-step-1-done"));
        assert!(trek.visible(cx, "start-step-2-now"));
        trek.click(cx, "connect-sign-in");
        trek.update(cx, |ws, _| ws.mock_agent = true);
        cx.executor().advance_clock(Duration::from_secs(5));
        trek.render(cx);
        assert!(trek.read(cx, |ws, _| ws.connect.is_none()));
        assert!(!trek.visible(cx, "connect-agent"));
        assert_eq!(trek.read(cx, |ws, _| ws.draft_prefs.agent.clone()), mock());
    });
}

/// "Start free" installs OpenCode where it isn't, asks it what's free, and starts new threads on
/// one: a model is picked for the person only when it's one Trek has checked, else they choose, and
/// with nothing free there no paid model stands in.
#[test]
fn start_free_puts_new_threads_on_a_free_model_and_never_a_paid_one() {
    use trek_agents::opencode_free::FreeModel;
    use trek_app::setup::{Stage, free_agent};
    run(async |cx| {
        let trek = open(cx);
        trek.update(cx, |ws, cx| {
            ws.mock_agent = false;
            ws.agents.clear();
            ws.new_thread(cx);
        });
        trek.render(cx);
        let stage = |cx: &mut TestAppContext| {
            trek.read(cx, |ws, _| {
                ws.connect
                    .clone()
                    .map(|c| (c.agent == free_agent(), c.stage))
            })
        };
        let listed = |cx: &mut TestAppContext, ids: &[&str]| {
            let free = ids.iter().map(|id| FreeModel::of(id)).collect();
            trek.update(cx, |ws, cx| ws.free_listed(free, cx));
            trek.render(cx);
        };
        trek.click(cx, "connect-free-go");
        trek.render(cx);
        assert_eq!(stage(cx), Some((true, Stage::Installing)));
        assert!(trek.visible(cx, "start-step-1-busy"));
        cx.executor().advance_clock(Duration::from_secs(2));
        trek.render(cx);
        assert_eq!(stage(cx), Some((true, Stage::Choosing)));
        assert!(trek.visible(cx, "start-step-1-done") && trek.visible(cx, "start-step-2-busy"));
        // Nothing free: said, with the ways on, and nothing set.
        let model = trek.read(cx, |ws, _| ws.settings.general.default_model.clone());
        listed(cx, &[]);
        assert!(trek.visible(cx, "start-step-2-failed"));
        assert!(trek.visible(cx, "connect-openrouter-instead"));
        assert!(
            !trek.visible(cx, "connect-terminal"),
            "nothing to type there"
        );
        assert_eq!(
            trek.read(cx, |ws, _| ws.settings.general.default_model.clone()),
            model
        );
        // None Trek has checked and picks, only a new one of a family it picks from: theirs to
        // choose or to start another way, nothing set, and only one that was offered.
        trek.click(cx, "connect-retry");
        listed(cx, &["opencode/big-pickle", "opencode/deepseek-v5-free"]);
        assert!(trek.visible(cx, "start-step-1-done") && trek.visible(cx, "start-step-2-now"));
        assert!(
            trek.visible(cx, "connect-others"),
            "the other ways to start"
        );
        assert_eq!(
            trek.read(cx, |ws, _| ws.settings.general.default_model.clone()),
            model
        );
        trek.update(cx, |ws, cx| ws.choose_free_model("opencode/gpt-5", cx));
        assert!(trek.read(cx, |ws, _| ws.connect.is_some()));
        trek.click(cx, "connect-cancel");
        trek.render(cx);
        // One it has checked: no question, and new threads start there.
        trek.click(cx, "connect-free-go");
        listed(
            cx,
            &["opencode/deepseek-v5-free", "opencode/hy4-flash-free"],
        );
        let picked = Some("opencode/hy4-flash-free".to_string());
        trek.read(cx, |ws, _| {
            assert!(ws.connect.is_none());
            assert_eq!(ws.draft_prefs.agent, free_agent());
            assert_eq!(ws.draft_prefs.model, picked);
            assert_eq!(ws.settings.general.default_agent, free_agent().key());
            assert_eq!(ws.settings.general.default_model, picked);
        });
    });
}

/// An OpenCode that "Start free" put here isn't an agent to start with until a model is picked:
/// after Back, a Cancel or a failure the choices are still there and Send stays off. One that was
/// off in Settings is off again.
#[test]
fn a_free_start_left_half_way_never_leaves_opencode_answering() {
    use trek_agents::opencode_free::FreeModel;
    use trek_app::setup::{Stage, free_agent, openrouter_agent};
    use trek_app::workspace::Scope;
    use trek_core::detect::{Availability, DetectedAgent};
    run(async |cx| {
        let trek = open(cx);
        trek.update(cx, |ws, cx| {
            ws.mock_agent = false;
            ws.agents.clear();
            ws.new_thread(cx);
        });
        trek.render(cx);
        trek.click(cx, "connect-free-go");
        // It installed, and answered Trek.
        trek.update(cx, |ws, cx| {
            ws.agents.push(DetectedAgent {
                agent: free_agent(),
                name: "OpenCode".into(),
                path: Some("/nowhere/opencode".into()),
                version: None,
                availability: Availability::Ready,
                models: vec![],
                install_hint: None,
            });
            ws.acp_info
                .insert(free_agent().key(), Ok(Default::default()));
            cx.notify();
        });
        let waits = |cx: &mut TestAppContext, trek: &Trek| {
            trek.render(cx);
            assert!(trek.read(cx, |ws, _| ws.no_agent_yet(&Scope::Main)));
            assert!(trek.visible(cx, "no-agent"));
        };
        waits(cx, &trek);
        trek.update(cx, |ws, cx| ws.free_listed(vec![], cx));
        waits(cx, &trek);
        // The other free way, from there: its own failure stays up to be read.
        trek.click(cx, "connect-openrouter-instead");
        waits(cx, &trek);
        trek.update(cx, |ws, cx| {
            let c = ws.connect.as_mut().unwrap();
            assert_eq!(c.agent, openrouter_agent());
            c.stage = Stage::Failed("The sign-in page was closed.".into());
            cx.notify();
        });
        waits(cx, &trek);
        assert!(trek.visible(cx, "connect-retry"));
        trek.click(cx, "connect-cancel");
        waits(cx, &trek);
        assert!(trek.visible(cx, "connect-free-go"));
        // Off in Settings: on only while it's being set up, or once it is.
        trek.update(cx, |ws, cx| {
            ws.settings.disabled_agents.push(free_agent().key());
            cx.notify();
        });
        let off = |cx: &mut TestAppContext| {
            trek.read(cx, |ws, _| {
                ws.settings.disabled_agents.contains(&free_agent().key())
            })
        };
        trek.render(cx);
        trek.click(cx, "connect-free-go");
        trek.render(cx);
        assert!(!off(cx));
        trek.click(cx, "connect-cancel");
        waits(cx, &trek);
        assert!(off(cx));
        trek.click(cx, "connect-free-go");
        trek.update(cx, |ws, cx| {
            ws.free_listed(vec![FreeModel::of("opencode/hy4-flash-free")], cx)
        });
        trek.render(cx);
        assert!(!off(cx));
        assert!(trek.read(cx, |ws, _| !ws.no_agent_yet(&Scope::Main)));
    });
}

/// A step that failed says what happened, and offers it again or the free start instead.
#[test]
fn a_failed_setup_offers_it_again_or_the_free_start() {
    use trek_app::setup::{Connect, Stage, free_agent};
    run(async |cx| {
        let trek = open(cx);
        trek.update(cx, |ws, cx| {
            ws.mock_agent = false;
            ws.agents.clear();
            ws.new_thread(cx);
        });
        let fail = |cx: &mut TestAppContext, installed| {
            trek.update(cx, |ws, cx| {
                ws.connect = Some(Connect {
                    agent: AgentId::ClaudeCode,
                    stage: Stage::Failed("It stopped.".into()),
                    installed,
                    line: Default::default(),
                    url: None,
                });
                cx.notify();
            });
            trek.render(cx);
        };
        // Which step it was: the install, or the sign-in after it.
        fail(cx, false);
        assert!(trek.visible(cx, "start-step-1-failed"));
        fail(cx, true);
        assert!(trek.visible(cx, "start-step-1-done"));
        assert!(trek.visible(cx, "start-step-2-failed"));
        assert!(trek.visible(cx, "connect-retry") && trek.visible(cx, "connect-terminal"));
        trek.click(cx, "connect-free-instead");
        trek.render(cx);
        assert_eq!(
            trek.read(cx, |ws, _| ws.connect.clone().map(|c| c.agent)),
            Some(free_agent())
        );
        // Try again starts the same one over, and Back leaves the choices.
        fail(cx, true);
        trek.click(cx, "connect-retry");
        trek.render(cx);
        assert!(matches!(
            trek.read(cx, |ws, _| ws.connect.clone().map(|c| (c.agent, c.stage))),
            Some((AgentId::ClaudeCode, Stage::SigningIn | Stage::Installing))
        ));
        fail(cx, true);
        trek.click(cx, "connect-cancel");
        trek.render(cx);
        assert!(trek.visible(cx, "connect-claude-go"));
    });
}

/// With no agent ready the message can be written already. Nothing sends it, no agent is named,
/// and it's still there, to send, once one is set up.
#[test]
fn a_message_written_before_there_is_an_agent_waits_for_one() {
    run(async |cx| {
        let trek = open(cx);
        trek.update(cx, |ws, cx| {
            ws.mock_agent = false;
            ws.agents.clear();
            ws.new_thread(cx);
        });
        trek.render(cx);
        assert!(trek.visible(cx, "no-agent"));
        for names_one in ["model-pill", "access-pill", "plan-pill", "composer-status"] {
            assert!(!trek.visible(cx, names_one), "{names_one}");
        }
        let threads = trek.read(cx, |ws, _| ws.threads.len());
        trek.type_text(cx, "Fix the login page");
        trek.press(cx, "enter");
        trek.render(cx);
        assert_eq!(trek.composer_text(cx), "Fix the login page");
        trek.click(cx, "send");
        trek.render(cx);
        assert_eq!(trek.composer_text(cx), "Fix the login page");
        assert_eq!(trek.read(cx, |ws, _| ws.threads.len()), threads);
        // Another screen and back, then the whole setup.
        trek.update(cx, |ws, cx| {
            ws.navigate(Route::Settings(SettingsPage::Models), cx)
        });
        trek.render(cx);
        trek.update(cx, |ws, cx| ws.leave_settings(cx));
        trek.render(cx);
        trek.click(cx, "connect-claude-go");
        cx.executor().advance_clock(Duration::from_secs(5));
        trek.render(cx);
        trek.click(cx, "connect-sign-in");
        trek.update(cx, |ws, _| ws.mock_agent = true);
        cx.executor().advance_clock(Duration::from_secs(5));
        trek.render(cx);
        assert!(!trek.visible(cx, "no-agent") && trek.visible(cx, "model-pill"));
        assert_eq!(trek.composer_text(cx), "Fix the login page");
        trek.click(cx, "send");
        trek.render(cx);
        assert_eq!(trek.read(cx, |ws, _| ws.threads.len()), threads + 1);
        assert_eq!(trek.composer_text(cx), "");
    });
}

/// "No agent yet" is said only where it's so: not on Study, which has its own words, and not while
/// a later look for agents runs, which leaves the panel up and Send off. A setup waiting for the
/// user goes away once an agent is ready another way, and one never set up isn't started early.
#[test]
fn the_setup_panel_stands_exactly_while_no_agent_is_ready() {
    use trek_app::setup::{Connect, Stage};
    use trek_app::workspace::Scope;
    run(async |cx| {
        let trek = open(cx);
        let project = trek.project.clone();
        trek.update(cx, |ws, cx| {
            ws.mock_agent = false;
            ws.agents.clear();
            ws.navigate(
                Route::Draft {
                    project: Some(project),
                },
                cx,
            );
        });
        trek.render(cx);
        trek.type_text(cx, "Fix the login page");
        trek.render(cx);
        assert!(trek.read(cx, |ws, _| ws.warm.is_none()), "nothing to start");
        // Launch's own look isn't over: nothing is known yet. A later one leaves it as it is.
        trek.update(cx, |ws, cx| {
            ws.detecting = true;
            cx.notify();
        });
        trek.render(cx);
        assert!(!trek.visible(cx, "connect-agent"));
        trek.update(cx, |ws, cx| {
            ws.looked = true;
            cx.notify();
        });
        trek.render(cx);
        assert!(trek.visible(cx, "connect-agent") && trek.visible(cx, "no-agent"));
        trek.press(cx, "enter");
        trek.render(cx);
        assert_eq!(trek.composer_text(cx), "Fix the login page");
        trek.update(cx, |ws, cx| {
            ws.detecting = false;
            ws.navigate(Route::Study, cx);
        });
        trek.render(cx);
        assert!(!trek.read(cx, |ws, _| ws.no_agent_yet(&Scope::Main)));
        // Installed, its sign-in not pressed; then an agent is ready some other way.
        trek.update(cx, |ws, cx| {
            ws.new_thread(cx);
            ws.connect = Some(Connect {
                agent: AgentId::ClaudeCode,
                stage: Stage::ToSignIn,
                installed: true,
                line: Default::default(),
                url: None,
            });
            cx.notify();
        });
        trek.render(cx);
        assert!(trek.visible(cx, "connect-sign-in"));
        trek.update(cx, |ws, cx| {
            ws.mock_agent = true;
            cx.notify();
        });
        trek.render(cx);
        assert!(trek.read(cx, |ws, _| ws.connect.is_none()));
        assert!(!trek.visible(cx, "connect-agent") && trek.visible(cx, "model-pill"));
    });
}

/// Both first-run screens at Trek's smallest window, and with large text: the welcome drops its
/// picture and keeps its words and buttons, and the setup panel leaves the message box on screen.
#[test]
fn the_first_run_screens_fit_the_smallest_window_and_large_text() {
    run(async |cx| {
        let trek = open(cx);
        let fits = |cx: &mut TestAppContext, id: &'static str, w: f32, h: f32| {
            let b = trek
                .bounds(cx, id)
                .unwrap_or_else(|| panic!("{id} at {w}x{h}"));
            assert!(
                b.left() >= px(0.)
                    && b.top() >= px(0.)
                    && b.right() <= px(w)
                    && b.bottom() <= px(h),
                "{id} is cut off at {w}x{h}: {b:?}"
            );
        };
        for (w, h, text, picture) in [
            (1280., 820., 14., true),
            (760., 480., 14., false),
            (1280., 480., 14., false),
            (1280., 820., 20., false),
        ] {
            cx.simulate_window_resize(trek.window, size(px(w), px(h)));
            cx.update(|cx| trek_app::system::apply_ui_font_size(text, cx));
            trek.update(cx, |ws, cx| {
                ws.mock_agent = true;
                ws.open_onboarding(None, cx);
            });
            trek.render(cx);
            assert_eq!(trek.visible(cx, "ob-picture"), picture, "{w}x{h} at {text}");
            for id in ["ob-start", "ob-setup-first"] {
                fits(cx, id, w, h);
            }
            trek.update(cx, |ws, cx| {
                ws.finish_onboarding(None, cx);
                ws.mock_agent = false;
                ws.agents.clear();
                ws.new_thread(cx);
            });
            trek.render(cx);
            for id in ["connect-agent", "composer-card", "send"] {
                fits(cx, id, w, h);
            }
        }
    });
}

/// Each permission is asked for when its feature first needs it, on a card that says why in one
/// line: computer use's first call, and a folder macOS refused an agent. Once on its own; it goes
/// by itself when granted.
#[test]
fn permissions_are_asked_for_in_context_once() {
    use trek_app::permissions::{Permission, Status, fake};
    use trek_app::setup::Feature;
    run(async |cx| {
        let trek = open(cx);
        let id = trek.update(cx, |ws, cx| {
            let t = ws
                .store
                .create_thread(
                    Some(&trek.project),
                    mock(),
                    None,
                    trek_core::Effort::Medium,
                    HandHolding::Auto,
                )
                .expect("thread");
            ws.reload(cx);
            ws.navigate(Route::Thread(t.id.clone()), cx);
            t.id
        });
        trek.render(cx);
        assert!(!trek.visible(cx, "permission-ask"));
        let call = |n: usize| AgentEvent::ToolStarted {
            id: format!("c{n}"),
            title: "mcp__trek-computer__screenshot".into(),
            detail: String::new(),
        };
        trek.update(cx, |ws, cx| ws.apply_events(&id, vec![call(1)], cx));
        trek.render(cx);
        assert_eq!(
            trek.read(cx, |ws, _| ws.permission_ask.clone()),
            Some(Feature::ComputerUse)
        );
        assert!(trek.visible(cx, "permission-ask"));
        // The system's own prompt first.
        trek.click(cx, "ask-grant-accessibility");
        assert_eq!(fake::prompted(), [Permission::Accessibility]);
        // Granted: the card goes within a second.
        fake::set(Permission::Accessibility, Status::Granted);
        fake::set(Permission::ScreenRecording, Status::Granted);
        cx.executor().advance_clock(Duration::from_secs(2));
        trek.render(cx);
        assert!(!trek.visible(cx, "permission-ask"));
        // Not again on its own.
        fake::set(Permission::Accessibility, Status::NotYet);
        trek.update(cx, |ws, cx| ws.apply_events(&id, vec![call(2)], cx));
        assert_eq!(trek.read(cx, |ws, _| ws.permission_ask.clone()), None);

        // macOS kept an agent out of Documents: Full Disk Access, with the folder named.
        let home = trek_core::paths::home();
        let refused = vec![
            AgentEvent::ToolStarted {
                id: "ls".into(),
                title: "Bash".into(),
                detail: "ls ~/Documents/notes".into(),
            },
            AgentEvent::ToolFinished {
                id: "ls".into(),
                output: format!(
                    "ls: {}/Documents/notes: Operation not permitted",
                    home.display()
                ),
                ok: false,
            },
        ];
        trek.update(cx, |ws, cx| ws.apply_events(&id, refused, cx));
        trek.render(cx);
        assert_eq!(
            trek.read(cx, |ws, _| ws.permission_ask.clone()),
            Some(Feature::ProtectedFolder("~/Documents".into()))
        );
        trek.click(cx, "ask-grant-full-disk");
        assert_eq!(fake::opened().last(), Some(&Permission::FullDiskAccess));
        trek.click(cx, "ask-dismiss");
        trek.render(cx);
        assert!(!trek.visible(cx, "permission-ask"));
        let s = Settings::load();
        assert!(s.onboarding.asked.contains(&"computer-use".to_string()));
        assert!(s.onboarding.asked.contains(&"protected-folder".to_string()));
    });
}

#[cfg(target_os = "macos")]
#[test]
fn the_permissions_step_asks_once_then_opens_the_pane_and_follows_the_system() {
    use trek_app::permissions::{Permission, Status, fake};
    run(async |cx| {
        let trek = open(cx);
        fake::set(Permission::Microphone, Status::Granted);
        fake::set(Permission::SpeechRecognition, Status::Denied);
        trek.update(cx, |ws, cx| {
            ws.open_onboarding(Some(trek_app::onboarding::Step::Permissions), cx)
        });
        trek.render(cx);
        assert!(trek.visible(cx, "ob-perm-microphone-on"), "allowed");
        assert!(
            trek.visible(cx, "ob-perm-accessibility"),
            "a button to allow"
        );
        assert!(
            trek.visible(cx, "ob-drag-accessibility"),
            "Trek's icon to drag in"
        );
        assert!(
            !trek.visible(cx, "ob-drag-microphone"),
            "no list to drop on"
        );

        // The first press shows macOS's prompt; the next opens the pane, with the helper.
        trek.click(cx, "ob-perm-accessibility");
        assert_eq!(fake::prompted(), [Permission::Accessibility]);
        trek.render(cx);
        trek.click(cx, "ob-perm-accessibility");
        assert_eq!(fake::opened(), [Permission::Accessibility]);
        // Turned down: straight to the pane, no prompt.
        trek.click(cx, "ob-perm-speech");
        assert_eq!(
            fake::opened(),
            [Permission::Accessibility, Permission::SpeechRecognition]
        );
        assert_eq!(fake::prompted(), [Permission::Accessibility]);

        // Granted in System Settings: the row says so within a second, without a click.
        fake::set(Permission::Accessibility, Status::Granted);
        cx.executor().advance_clock(Duration::from_secs(2));
        trek.render(cx);
        assert!(trek.visible(cx, "ob-perm-accessibility-on"));
        assert!(!trek.visible(cx, "ob-drag-accessibility"));
    });
}

#[test]
fn every_screen_renders_in_both_themes() {
    run(async |cx| {
        let trek = open(cx);
        std::fs::write(trek.project.join("README.md"), "# Demo").expect("a file to mention");
        let id = trek.update(cx, |ws, cx| {
            let t = ws
                .store
                .create_thread(
                    Some(&trek.project),
                    mock(),
                    None,
                    trek_core::Effort::Medium,
                    HandHolding::Auto,
                )
                .expect("thread");
            store_items(&ws.store, &t.id, transcript(3));
            populate(&ws.store, 20);
            ws.reload(cx);
            t.id
        });
        let pages: Vec<SettingsPage> = trek_app::settings_view::all_pages().collect();
        // No App Snapshots page where nothing can take one: Linux under a test, which stands in
        // for no desktop here (`tests/snapshots.rs` does, and has the page). Get Set Up is one
        // of them, though the list only has it until setup is over.
        let all = if trek_app::words::is_linux() { 19 } else { 20 };
        assert_eq!(pages.len(), all, "every page is listed");
        for choice in [ThemeChoice::Paper, ThemeChoice::Night] {
            theme(cx, choice);
            assert_eq!(
                cx.update(|cx| gpui_kit::component::ActiveTheme::theme(cx).mode.is_dark()),
                choice == ThemeChoice::Night
            );
            trek.update(cx, |ws, cx| {
                ws.navigate(
                    Route::Draft {
                        project: Some(trek.project.clone()),
                    },
                    cx,
                )
            });
            trek.render(cx);
            // The composer's menus: model, consult, access, attach, and the / @ $ pickers.
            for (pill, opens) in [
                ("model-pill", Some("model-menu-body")),
                ("consult-pill", Some("consult-menu-body")),
                ("access-pill", Some("access-menu-body")),
                ("attach", None),
            ] {
                trek.click(cx, pill);
                trek.render(cx);
                if let Some(opens) = opens {
                    assert!(trek.visible(cx, opens), "{pill} opens {opens}");
                }
                trek.press(cx, "escape");
                trek.render(cx);
            }
            // Commands, the project's files (listed off the main thread), and skills (the mock
            // agent has none, so that picker stays shut).
            for (trigger, opens) in [("/", true), ("@", true), ("$", false)] {
                trek.type_text(cx, trigger);
                until(cx, &format!("the {trigger} picker"), |cx| {
                    trek.render(cx);
                    trek.visible(cx, "picker-list") == opens
                });
                trek.press(cx, "backspace");
                trek.render(cx);
            }
            // A thread with code, paths and tool rows, then each kind of card over it.
            trek.update(cx, |ws, cx| ws.navigate(Route::Thread(id.clone()), cx));
            trek.render(cx);
            let question = trek_agents::Question {
                question: "Which database?".into(),
                header: "Database".into(),
                options: vec![
                    ("SQLite".into(), "One file.".into()),
                    ("Postgres".into(), String::new()),
                ],
                multi: false,
                secret: false,
            };
            for (rid, prompt) in [
                ("perm", None),
                ("q", Some(trek_agents::Prompt::Questions(vec![question]))),
                (
                    "plan",
                    Some(trek_agents::Prompt::Plan(
                        "## Plan\n\n1. Add `src/auth.rs`\n2. Test it".into(),
                    )),
                ),
            ] {
                let ask = AgentEvent::PermissionRequest {
                    request_id: rid.into(),
                    title: "Run command".into(),
                    detail: "cargo test".into(),
                    prompt,
                    call: None,
                };
                trek.update(cx, |ws, cx| ws.apply_events(&id, vec![ask], cx));
                trek.render(cx);
                trek.update(cx, |ws, cx| {
                    ws.apply_events(
                        &id,
                        vec![AgentEvent::PermissionResolved {
                            request_id: rid.into(),
                        }],
                        cx,
                    )
                });
            }
            // The palette over it, then the right panel's tools. The terminal (a shell), the
            // browser (a native web view) and the simulator (Xcode's tools) reach outside the
            // test, so only the panels drawn by Trek alone are opened here.
            trek.press(cx, "secondary-k");
            trek.render(cx);
            assert!(trek.visible(cx, "palette"));
            trek.press(cx, "escape");
            let panel = cx.read(|cx| trek.root.read(cx).right_panel.clone());
            for tool in [PanelTool::Git, PanelTool::Explorer, PanelTool::SideChat] {
                trek.window(cx, |window, cx| {
                    panel.update(cx, |p, cx| p.open_tool(tool, window, cx))
                });
                trek.render(cx);
            }
            // Put away for the next theme: the side chat's model pill is a second "model-pill".
            panel.update(cx, |p, cx| p.toggle(cx));
            for page in &pages {
                trek.update(cx, |ws, cx| ws.navigate(Route::Settings(*page), cx));
                trek.render(cx);
            }
            trek.update(cx, |ws, cx| ws.navigate(Route::Onboarding, cx));
            trek.render(cx);
        }
    });
}

#[test]
fn the_palette_moves_by_keyboard_and_keeps_the_selection_in_view() {
    run(async |cx| {
        let trek = open(cx);
        trek.update(cx, |ws, cx| {
            populate(&ws.store, 30);
            ws.reload(cx);
        });
        trek.press(cx, "secondary-k");
        trek.render(cx);
        assert!(trek.visible(cx, "palette"));
        let palette = cx.read(|cx| trek.root.read(cx).palette.clone());
        let selected = |cx: &TestAppContext| palette.read_with(cx, |p, _| p.selected());
        assert_eq!(selected(cx), 0);
        assert!(trek.visible(cx, ("palette-row", 0usize)));
        // Down through more rows than fit: the one selected is always on screen.
        let mut far = 0;
        for i in 1..=30usize {
            trek.press(cx, "down");
            trek.render(cx);
            let s = selected(cx);
            assert!(
                trek.visible(cx, ("palette-row", s)),
                "row {s} after {i} presses"
            );
            far = far.max(s);
        }
        assert!(
            far >= 20 && !trek.visible(cx, ("palette-row", 0usize)),
            "scrolled down"
        );
        // Back up, all the way to the top, and around to the bottom.
        for _ in 0..far {
            trek.press(cx, "up");
        }
        trek.render(cx);
        assert_eq!(selected(cx), 0);
        assert!(trek.visible(cx, ("palette-row", 0usize)));
        trek.press(cx, "up");
        trek.render(cx);
        let last = selected(cx);
        assert!(last > far, "wrapped to the last row ({last})");
        assert!(trek.visible(cx, ("palette-row", last)));

        // Typing filters; Return opens the top match.
        trek.type_text(cx, "Thread 7: fix");
        trek.render(cx);
        assert_eq!(selected(cx), 0, "a new query starts at the top");
        trek.press(cx, "enter");
        let opened = trek
            .read(cx, |ws, _| ws.current_thread().map(|t| t.title.clone()))
            .expect("a thread opened");
        assert!(opened.starts_with("Thread 7:"), "{opened}");
        assert!(!trek.visible(cx, "palette"));

        // Escape closes it and gives the keyboard back to the composer.
        trek.press(cx, "secondary-k");
        assert!(trek.visible(cx, "palette"));
        trek.press(cx, "escape");
        assert!(!trek.visible(cx, "palette"));
        trek.type_text(cx, "hello");
        assert_eq!(trek.composer_text(cx), "hello");
    });
}

/// An image still being saved when the user moves to another thread belongs to the thread it
/// was pasted into, not the one on screen when it lands.
#[test]
fn a_pasted_image_lands_in_the_thread_it_was_pasted_into() {
    run(async |cx| {
        let trek = open(cx);
        let composer = cx.read(|cx| trek.root.read(cx).composer.clone());
        let a = trek.quiet_thread(cx);
        let b = trek.quiet_thread(cx);
        let image = gpui_kit::Image::from_bytes(gpui_kit::ImageFormat::Png, png());
        cx.write_to_clipboard(ClipboardItem::new_image(&image));
        // Paste into B and move to A in the same breath, before the save can land.
        let (ws, to) = (trek.ws.clone(), Route::Thread(a.clone()));
        trek.window(cx, |window, cx| {
            window.press("secondary-v", cx);
            ws.update(cx, |ws, cx| ws.navigate(to, cx));
        });
        until(cx, "the image to be saved", |cx| {
            composer.read_with(cx, |c, _| c.attached()).1 == 0
        });
        assert!(
            composer.read_with(cx, |c, _| c.attached()).0.is_empty(),
            "A doesn't get B's image"
        );
        trek.update(cx, |ws, cx| ws.navigate(Route::Thread(b), cx));
        assert_eq!(
            composer.read_with(cx, |c, _| c.attached()).0.len(),
            1,
            "B has it"
        );
    });
}

/// A clipboard slow to answer (another device's) doesn't hold the window. Text then goes in where
/// it was asked for, or not at all once the user typed on; an image is attached even so, but never
/// to another thread's message.
#[test]
fn a_slow_clipboard_pastes_into_the_message_when_it_answers() {
    run(async |cx| {
        let trek = open(cx);
        let composer = cx.read(|cx| trek.root.read(cx).composer.clone());
        let attached = |cx: &TestAppContext| composer.read_with(cx, |c, _| c.attached());
        let a = trek.quiet_thread(cx);
        trek.quiet_thread(cx);
        cx.write_to_clipboard(ClipboardItem::new_string("cargo test".into()));

        let answer = cx.hold_clipboard();
        trek.press(cx, "secondary-v");
        assert_eq!(trek.composer_text(cx), "", "nothing yet, nothing waited");
        answer.send(()).unwrap();
        trek.render(cx);
        assert_eq!(trek.composer_text(cx), "cargo test");

        let answer = cx.hold_clipboard();
        trek.press(cx, "secondary-v");
        trek.type_text(cx, "!");
        answer.send(()).unwrap();
        trek.render(cx);
        assert_eq!(trek.composer_text(cx), "cargo test!", "the user typed on");

        let image = gpui_kit::Image::from_bytes(gpui_kit::ImageFormat::Png, png());
        cx.write_to_clipboard(ClipboardItem::new_image(&image));
        let answer = cx.hold_clipboard();
        trek.press(cx, "secondary-v");
        trek.type_text(cx, "?");
        assert_eq!(attached(cx), (vec![], 0));
        answer.send(()).unwrap();
        until(cx, "the image to be saved", |cx| {
            let (images, saving) = attached(cx);
            images.len() == 1 && saving == 0
        });
        assert_eq!(trek.composer_text(cx), "cargo test!?");

        let answer = cx.hold_clipboard();
        trek.press(cx, "secondary-v");
        trek.update(cx, |ws, cx| ws.navigate(Route::Thread(a), cx));
        answer.send(()).unwrap();
        trek.render(cx);
        assert_eq!(attached(cx), (vec![], 0), "not in another thread's message");
    });
}

#[test]
fn a_pasted_screenshot_is_saved_attached_and_sent() {
    run(async |cx| {
        let trek = open(cx);
        let composer = cx.read(|cx| trek.root.read(cx).composer.clone());
        // Text pastes as text.
        cx.write_to_clipboard(ClipboardItem::new_string("cargo test".into()));
        trek.press(cx, "secondary-v");
        assert_eq!(trek.composer_text(cx), "cargo test");
        // Image data becomes a file in Trek's data folder, attached to the message.
        let image = gpui_kit::Image::from_bytes(gpui_kit::ImageFormat::Png, png());
        cx.write_to_clipboard(ClipboardItem::new_image(&image));
        trek.press(cx, "secondary-v");
        until(cx, "the image to be saved", |cx| {
            composer.read_with(cx, |c, _| c.attached()).0.len() == 1
                && composer.read_with(cx, |c, _| c.attached()).1 == 0
        });
        let path = composer.read_with(cx, |c, _| c.attached()).0[0].clone();
        assert_eq!(path.extension().and_then(|e| e.to_str()), Some("png"));
        assert_eq!(std::fs::read(&path).expect("saved"), png());
        assert_eq!(
            trek.composer_text(cx),
            "cargo test",
            "the text is untouched"
        );
        trek.press(cx, "enter");
        let id = trek.thread_id(cx);
        let images = trek
            .items(cx, &id)
            .into_iter()
            .find_map(|i| {
                if let Item::User { images, .. } = i {
                    Some(images)
                } else {
                    None
                }
            })
            .expect("sent");
        assert_eq!(images, [path.display().to_string()]);
        assert!(
            composer.read_with(cx, |c, _| c.attached()).0.is_empty(),
            "the outbox empties on send"
        );
        trek.wait_done(cx, &id, RunState::Idle).await;
    });
}

fn git_init(dir: &Path) {
    assert!(
        std::process::Command::new("git")
            .args(["init", "-q"])
            .current_dir(dir)
            .status()
            .expect("git")
            .success()
    );
}

#[test]
fn project_actions_run_in_the_project_folder() {
    run(async |cx| {
        let trek = open(cx);
        git_init(&trek.project);
        let sub = trek.project.join("crates").join("app");
        std::fs::create_dir_all(&sub).unwrap();
        let ran = runs(&trek, cx);
        let project = trek.project.clone();
        trek.update(cx, |ws, cx| {
            ws.update_project_prefs(
                &project,
                |p| {
                    p.actions = vec![ProjectAction {
                        name: "Check".into(),
                        command: "true".into(),
                    }]
                },
                cx,
            )
        });

        // From the title bar's Run menu, on a thread working in a subfolder.
        let id = trek.update(cx, |ws, cx| {
            let t = ws
                .store
                .create_thread(
                    Some(&sub),
                    mock(),
                    None,
                    trek_core::Effort::Medium,
                    HandHolding::Auto,
                )
                .expect("thread");
            ws.reload(cx);
            ws.navigate(Route::Thread(t.id.clone()), cx);
            t.id
        });
        trek.render(cx);
        assert!(trek.visible(cx, "hub"));
        // Pinned open: no click to show it, and running an action leaves it up.
        assert!(trek.visible(cx, "hub-card"));
        trek.click(cx, "hub-run");
        assert!(
            trek.visible(cx, "hub-card"),
            "running an action leaves the hub up"
        );
        assert_eq!(
            *ran.borrow(),
            [("true".to_string(), Some(project.clone()))],
            "the project's folder, not the thread's subfolder"
        );
        assert_eq!(trek.read(cx, |ws, _| ws.route.clone()), Route::Thread(id));

        // From Settings → Project, with another project on screen before: that project's folder,
        // with a new thread in it beside the terminal.
        let other = new_project("other");
        trek.update(cx, |ws, cx| {
            ws.add_project(other.clone(), cx);
            ws.navigate(
                Route::Draft {
                    project: Some(other.clone()),
                },
                cx,
            );
        });
        let pid = trek
            .read(cx, |ws, _| {
                ws.projects
                    .iter()
                    .find(|p| p.path == project)
                    .map(|p| p.id.clone())
            })
            .expect("project");
        trek.update(cx, |ws, cx| ws.open_project_settings(Some(pid), cx));
        // Tall enough for the Actions section without scrolling.
        cx.simulate_window_resize(
            trek.window,
            gpui_kit::size(gpui_kit::px(1280.), gpui_kit::px(1800.)),
        );
        trek.render(cx);
        trek.click(cx, "action-run-0");
        assert_eq!(
            ran.borrow().last(),
            Some(&("true".to_string(), Some(project.clone())))
        );
        assert_eq!(
            trek.read(cx, |ws, _| ws.route.clone()),
            Route::Draft {
                project: Some(project.clone())
            }
        );

        // An action with nothing to run does nothing.
        trek.update(cx, |ws, cx| {
            ws.run_project_action(project.clone(), "  ".into(), cx)
        });
        assert_eq!(ran.borrow().len(), 2);
    });
}

#[test]
fn the_run_menu_offers_to_add_actions_and_runs_them_as_edited() {
    run(async |cx| {
        let trek = open(cx);
        git_init(&trek.project);
        let ran = runs(&trek, cx);
        let project = trek.project.clone();
        let pid = trek
            .read(cx, |ws, _| {
                ws.projects
                    .iter()
                    .find(|p| p.path == project)
                    .map(|p| p.id.clone())
            })
            .expect("project");
        let id = trek.update(cx, |ws, cx| {
            let t = ws
                .store
                .create_thread(
                    Some(&project),
                    mock(),
                    None,
                    trek_core::Effort::Medium,
                    HandHolding::Auto,
                )
                .expect("thread");
            ws.reload(cx);
            ws.navigate(Route::Thread(t.id.clone()), cx);
            t.id
        });
        let open_thread = |trek: &Trek, cx: &mut TestAppContext| {
            trek.update(cx, |ws, cx| ws.navigate(Route::Thread(id.clone()), cx));
            trek.render(cx);
        };

        // No actions yet: the hub's Run row adds one, on this project's settings.
        trek.render(cx);
        assert!(trek.visible(cx, "hub"));
        assert!(
            !trek.visible(cx, "hub-run-more"),
            "nothing to list: no caret"
        );
        trek.click(cx, "hub-run");
        assert!(ran.borrow().is_empty());
        assert_eq!(
            trek.read(cx, |ws, _| (ws.route.clone(), ws.settings_project.clone())),
            (Route::Settings(SettingsPage::Project), Some(pid.clone()))
        );

        // Added, then edited: the row runs what's saved now.
        trek.update(cx, |ws, cx| {
            ws.update_project_prefs(
                &project,
                |p| {
                    p.actions = vec![ProjectAction {
                        name: "Test".into(),
                        command: "cargo test".into(),
                    }]
                },
                cx,
            )
        });
        open_thread(&trek, cx);
        trek.click(cx, "hub-run");
        assert_eq!(
            ran.borrow().last(),
            Some(&("cargo test".to_string(), Some(project.clone())))
        );
        trek.update(cx, |ws, cx| {
            ws.update_project_prefs(
                &project,
                |p| {
                    p.actions[0].command = "cargo test --workspace".into();
                    p.actions.push(ProjectAction {
                        name: "Serve".into(),
                        command: "npm run dev".into(),
                    });
                },
                cx,
            )
        });
        open_thread(&trek, cx);
        // The caret lists every action, and the way to edit them.
        for (ix, command) in [(0usize, "cargo test --workspace"), (1, "npm run dev")] {
            trek.click(cx, "hub-run-more");
            trek.click(cx, ("hub-run-action", ix));
            assert_eq!(
                ran.borrow().last(),
                Some(&(command.to_string(), Some(project.clone())))
            );
        }
        assert_eq!(ran.borrow().len(), 3);
        trek.click(cx, "hub-run-more");
        trek.click(cx, "hub-run-edit");
        assert_eq!(
            trek.read(cx, |ws, _| (ws.route.clone(), ws.settings_project.clone())),
            (Route::Settings(SettingsPage::Project), Some(pid))
        );
    });
}

#[test]
fn image_icons_are_copied_in_and_fall_back_when_gone() {
    run(async |cx| {
        let trek = open(cx);
        let project = trek.project.clone();
        let source = trek.project.join("logo.png");
        std::fs::write(&source, png()).unwrap();
        let pid = trek
            .read(cx, |ws, _| {
                ws.projects
                    .iter()
                    .find(|p| p.path == project)
                    .map(|p| p.id.clone())
            })
            .expect("project");
        trek.update(cx, |ws, cx| ws.open_project_settings(Some(pid), cx));
        trek.render(cx);
        trek.click(cx, "project-icon-file");
        assert!(cx.did_prompt_for_paths());
        let picked = source.clone();
        cx.simulate_path_prompt_response(move |_| Some(vec![picked]));
        cx.run_until_parked();
        let icon = trek
            .read(cx, |ws, _| ws.project_look(&project).icon)
            .expect("an icon");
        let copy = PathBuf::from(icon.strip_prefix("file:").expect("an image icon"));
        assert!(
            copy.starts_with(trek_core::paths::data_dir().join("project-icons")),
            "{copy:?}"
        );
        assert_eq!(
            std::fs::read(&copy).unwrap(),
            png(),
            "a copy, so the original can move"
        );
        std::fs::remove_file(&source).unwrap();
        // Drawn in the settings row, the title bar, the sidebar and the palette.
        trek.update(cx, |ws, cx| {
            ws.navigate(
                Route::Draft {
                    project: Some(project.clone()),
                },
                cx,
            )
        });
        trek.render(cx);
        trek.press(cx, "secondary-k");
        trek.render(cx);
        trek.press(cx, "escape");
        // The copy gone too: the monogram stands in, and nothing breaks.
        std::fs::remove_file(&copy).unwrap();
        trek.render(cx);
        trek.update(cx, |ws, cx| ws.open_project_settings(None, cx));
        trek.render(cx);
        // Reset goes back to the monogram for good.
        trek.click(cx, "project-icon-reset");
        assert_eq!(trek.read(cx, |ws, _| ws.project_look(&project).icon), None);
        // Cancelling the picker changes nothing.
        trek.click(cx, "project-icon-file");
        cx.simulate_path_prompt_response(|_| None);
        cx.run_until_parked();
        assert_eq!(trek.read(cx, |ws, _| ws.project_look(&project).icon), None);
    });
}

#[test]
fn a_thread_window_sends_to_its_own_thread() {
    run(async |cx| {
        let trek = open(cx);
        let popped = trek.quiet_thread(cx);
        let main = trek.quiet_thread(cx);
        let own = trek.open_thread_window(cx, &popped);
        cx.update_window(own, |_, window, cx| window.input("from its window", cx))
            .unwrap();
        cx.run_until_parked();
        cx.update_window(own, |_, window, cx| window.press("enter", cx))
            .unwrap();
        cx.run_until_parked();
        assert!(
            trek.items(cx, &popped)
                .iter()
                .any(|i| matches!(i, Item::User { text, .. } if text == "from its window"))
        );
        assert!(
            trek.items(cx, &main)
                .iter()
                .all(|i| !matches!(i, Item::User { .. }))
        );
        assert_eq!(trek.read(cx, |ws, _| ws.route.clone()), Route::Thread(main));
        trek.wait_done(cx, &popped, RunState::Idle).await;
    });
}

#[test]
fn an_update_shows_every_release_it_brings_and_the_history_before_it() {
    run(async |cx| {
        let trek = open(cx);
        let current = trek_core::update::current_version();
        let next = |minor: u64| semver::Version::new(current.major, current.minor + minor, 0);
        let release = |v: semver::Version| trek_core::changelog::Release {
            notes: format!("- **New** in {v}\n- Fixed `something`"),
            date: "2026-10-03T14:25:06Z".into(),
            url: format!("https://github.com/dokyit/Trek/releases/tag/v{v}"),
            prerelease: false,
            version: v,
        };
        trek.update(cx, |ws, cx| {
            ws.updater.changelog =
                vec![release(next(2)), release(next(1)), release(current.clone())];
            ws.updater.offer = Some(trek_core::update::AvailableUpdate {
                version: next(2),
                built: None,
                notes: "- **New** in the offer".into(),
                pub_date: String::new(),
                artifact: trek_core::update::Artifact {
                    url: "u".into(),
                    sha256: "s".into(),
                    signature: String::new(),
                },
            });
            ws.updater.status = trek_app::workspace::UpdateStatus::Available {
                version: next(2).to_string(),
            };
            let changes = ws.pending_changes().expect("an update on offer");
            assert_eq!(
                changes
                    .releases
                    .iter()
                    .map(|r| r.version.clone())
                    .collect::<Vec<_>>(),
                [next(2), next(1)]
            );
            ws.navigate(Route::Settings(SettingsPage::Updates), cx);
        });
        for choice in [ThemeChoice::Paper, ThemeChoice::Night] {
            theme(cx, choice);
            trek.render(cx);
            let scroll = |cx: &mut TestAppContext, by: f32| {
                trek.window(cx, |window, cx| {
                    window.scroll(
                        "settings-content",
                        gpui_kit::ScrollDelta::Pixels(gpui_kit::point(
                            gpui_kit::px(0.),
                            gpui_kit::px(by),
                        )),
                        cx,
                    )
                });
                trek.render(cx);
            };
            // The page's top: what the update brings.
            scroll(cx, 5000.);
            assert!(trek.visible(cx, "update-notes"), "what the update brings");
            // Releases and betas have tags to compare; nightlies don't.
            assert_eq!(
                trek.visible(cx, "compare-link"),
                !current.pre.starts_with("nightly")
            );
            // Under the settings (a PC's have one more row): the installed release before it.
            scroll(cx, -5000.);
            assert!(
                trek.visible(cx, "release-history"),
                "and the installed release before it"
            );
            // The sidebar's update card, back in the inbox.
            trek.update(cx, |ws, cx| {
                ws.navigate(
                    Route::Draft {
                        project: Some(trek.project.clone()),
                    },
                    cx,
                )
            });
            trek.render(cx);
            trek.click(cx, "updater");
            trek.render(cx);
            trek.click(cx, "updater-everything");
            trek.render(cx);
            assert!(
                trek.visible(cx, "updater-notes"),
                "the sidebar's update card lists them too"
            );
            // Back to the card, then away.
            trek.press(cx, "escape");
            trek.press(cx, "escape");
            trek.render(cx);
            assert!(!trek.visible(cx, "update-card"));
            trek.update(cx, |ws, cx| {
                ws.navigate(Route::Settings(SettingsPage::Updates), cx)
            });
        }
    });
}
