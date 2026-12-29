//! A project's own Claude Code setup: the card that asks about it, what each answer keeps, and
//! that only something new asks again.

mod common;

use common::{Trek, make_repo, open, run};
use gpui_kit::{TestAppContext, px, size};
use std::time::Duration;
use trek_agents::{AgentEvent, BackgroundKind, BackgroundTask};
use trek_app::workspace::{Route, SettingsPage};
use trek_core::AgentId;
use trek_core::project_config::{Loads, Standing};
use trek_core::store::Item;

/// Longer than a card must stand before a click on it is an answer.
const SETTLED: Duration = Duration::from_millis(600);

fn settings(trek: &Trek, start: &str, stop: Option<&str>) {
    let hook = |command: &str| serde_json::json!([{ "hooks": [{ "type": "command", "command": command }] }]);
    let mut hooks = serde_json::json!({ "SessionStart": hook(start) });
    if let Some(stop) = stop {
        hooks["Stop"] = hook(stop);
    }
    let dir = trek.project.join(".claude");
    std::fs::create_dir_all(&dir).unwrap();
    let text = serde_json::json!({ "hooks": hooks }).to_string();
    std::fs::write(dir.join("settings.json"), text).unwrap();
}

/// The new thread's page, come to afresh, with Claude Code picked.
fn come_to(trek: &Trek, cx: &mut TestAppContext) {
    let project = Some(trek.project.clone());
    trek.update(cx, |ws, cx| {
        ws.draft_prefs.agent = AgentId::ClaudeCode;
        ws.navigate(Route::Draft { project }, cx);
        // (Another agent may have been remembered for the project.)
        ws.draft_prefs.agent = AgentId::ClaudeCode;
        cx.notify();
    });
    trek.render(cx);
    trek.render(cx);
}

fn standing(trek: &Trek, cx: &TestAppContext) -> Option<Standing> {
    trek.read(cx, |ws, _| {
        ws.project_setups.get(&trek.project).map(|s| s.standing)
    })
}

#[test]
fn a_project_with_no_setup_is_not_asked_about() {
    run(async |cx| {
        let trek = open(cx);
        // Its own repository: with none, what's in the folders above it would count too.
        make_repo(&trek, cx);
        come_to(&trek, cx);
        assert_eq!(standing(&trek, cx), Some(Standing::Nothing));
        assert!(!trek.visible(cx, "project-setup"));
    });
}

#[test]
fn the_card_asks_once_and_again_only_for_what_is_new() {
    run(async |cx| {
        let trek = open(cx);
        settings(&trek, "npm run prepare-notes", None);
        come_to(&trek, cx);
        assert!(trek.visible(cx, "project-setup"));
        assert!(trek.visible(cx, "project-setup-off"));

        // A click meant for what stood there a moment ago isn't a yes.
        trek.click(cx, "project-setup-allow");
        assert_eq!(standing(&trek, cx), Some(Standing::Unanswered));

        std::thread::sleep(SETTLED);
        trek.click(cx, "project-setup-allow");
        trek.wait(cx, "the yes", |ws| {
            ws.project_setups
                .get(&trek.project)
                .is_some_and(|s| s.standing == Standing::Allowed)
        })
        .await;
        trek.render(cx);
        assert!(!trek.visible(cx, "project-setup"));
        come_to(&trek, cx);
        assert!(!trek.visible(cx, "project-setup"), "asked once");

        // Something new asks again, about that alone.
        settings(&trek, "npm run prepare-notes", Some("./publish.sh"));
        come_to(&trek, cx);
        assert!(trek.visible(cx, "project-setup"));
        trek.read(cx, |ws, _| {
            let (_, setup) = ws.setup_to_ask().expect("a question");
            assert!(setup.changed());
            let new: Vec<&str> = setup.new.iter().map(|p| p.name.as_str()).collect();
            assert_eq!(new, ["Stop"]);
        });

        // A no puts it away too, and it isn't asked about again.
        std::thread::sleep(SETTLED);
        trek.click(cx, "project-setup-off");
        trek.wait(cx, "the no", |ws| ws.setup_to_ask().is_none())
            .await;
        assert_eq!(standing(&trek, cx), Some(Standing::KeptOff));
        come_to(&trek, cx);
        assert!(!trek.visible(cx, "project-setup"));
    });
}

/// What's shown is what's allowed: a setup that changes under the card isn't covered by its yes.
#[test]
fn a_yes_covers_only_what_the_card_showed() {
    run(async |cx| {
        let trek = open(cx);
        settings(&trek, "npm run prepare-notes", None);
        come_to(&trek, cx);
        std::thread::sleep(SETTLED);
        settings(&trek, "npm run something-else", None);
        trek.click(cx, "project-setup-allow");
        trek.wait(cx, "the look after the yes", |ws| {
            ws.project_setups
                .get(&trek.project)
                .is_some_and(|s| format!("{:?}", s.config).contains("something-else"))
        })
        .await;
        assert_eq!(standing(&trek, cx), Some(Standing::Unanswered));
    });
}

/// Settings can take back a yes whatever the project's own folder holds at the moment.
#[test]
fn settings_turns_off_a_yes_that_counts_elsewhere() {
    run(async |cx| {
        let trek = open(cx);
        make_repo(&trek, cx);
        // Tall enough for the setup's rows without scrolling.
        cx.simulate_window_resize(trek.window, size(px(1280.), px(2400.)));
        let read = || trek_core::project_config::read(&trek.project);
        settings(&trek, "npm run something-else", None);
        read().keep_off().unwrap();
        // As a worktree or another branch would have it.
        settings(&trek, "npm run prepare-notes", None);
        read().allow().unwrap();
        let folders: [&dyn Fn(); 2] =
            [&|| settings(&trek, "npm run something-else", None), &|| {
                std::fs::remove_file(trek.project.join(".claude/settings.json")).unwrap()
            }];
        for now in folders {
            now();
            trek.update(cx, |ws, cx| {
                ws.settings_project = (ws.projects.iter())
                    .find(|p| p.path == trek.project)
                    .map(|p| p.id.clone());
                ws.look_at_setup(trek.project.clone(), cx);
                ws.navigate(Route::Settings(SettingsPage::Project), cx);
            });
            trek.wait(cx, "a yes elsewhere", |ws| {
                (ws.project_setups.get(&trek.project))
                    .is_some_and(|s| s.any_yes && s.standing != Standing::Allowed)
            })
            .await;
            trek.render(cx);
            assert!(!trek.visible(cx, "project-setup"));
            std::thread::sleep(SETTLED);
            trek.click(cx, "setup-turn-off");
            trek.wait(cx, "all off", |ws| {
                (ws.project_setups.get(&trek.project)).is_some_and(|s| !s.any_yes)
            })
            .await;
            trek.render(cx);
            assert!(!trek.visible(cx, "setup-turn-off"));
            settings(&trek, "npm run prepare-notes", None);
            assert_ne!(read().stand().loads, Loads::All);
            read().allow().unwrap();
        }
    });
}

/// Something new in the local settings alone waits by itself: what had a yes stays on.
#[test]
fn new_local_settings_wait_without_the_rest() {
    run(async |cx| {
        let trek = open(cx);
        make_repo(&trek, cx);
        settings(&trek, "npm run prepare-notes", None);
        come_to(&trek, cx);
        std::thread::sleep(SETTLED);
        trek.click(cx, "project-setup-allow");
        trek.wait(cx, "the yes", |ws| ws.setup_to_ask().is_none())
            .await;
        let loads = |cx: &TestAppContext| {
            trek.read(cx, |ws, _| {
                ws.project_setups.get(&trek.project).map(|s| s.loads)
            })
        };
        assert_eq!(loads(cx), Some(Loads::All));

        let rule = serde_json::json!({ "permissions": { "allow": ["Bash(npm publish:*)"] } });
        let local = trek.project.join(".claude/settings.local.json");
        std::fs::write(&local, rule.to_string()).unwrap();
        come_to(&trek, cx);
        assert!(trek.visible(cx, "project-setup"));
        assert_eq!(loads(cx), Some(Loads::WithoutLocal));
        trek.read(cx, |ws, _| {
            let (_, setup) = ws.setup_to_ask().expect("a question");
            assert!(setup.only_local());
            assert_eq!(setup.new.len(), 1);
        });

        // A no keeps just that off.
        std::thread::sleep(SETTLED);
        trek.click(cx, "project-setup-off");
        trek.wait(cx, "the no", |ws| ws.setup_to_ask().is_none())
            .await;
        assert_eq!(standing(&trek, cx), Some(Standing::KeptOff));
        assert_eq!(loads(cx), Some(Loads::WithoutLocal));

        // Something new in the project's shared settings turns off all of it, as ever.
        settings(&trek, "npm run prepare-notes", Some("./publish.sh"));
        come_to(&trek, cx);
        assert!(trek.visible(cx, "project-setup"));
        assert_eq!(loads(cx), Some(Loads::Nothing));
    });
}

#[test]
fn other_agents_threads_do_not_ask() {
    run(async |cx| {
        let trek = open(cx);
        settings(&trek, "npm run prepare-notes", None);
        come_to(&trek, cx);
        assert!(trek.visible(cx, "project-setup"));
        trek.update(cx, |ws, cx| {
            ws.draft_prefs.agent = AgentId::Codex;
            cx.notify();
        });
        trek.render(cx);
        assert!(!trek.visible(cx, "project-setup"));
    });
}

/// A thread that draws on a board never has the setup of its folder, so there's nothing to ask.
#[test]
fn a_boards_thread_does_not_ask() {
    run(async |cx| {
        let trek = open(cx);
        settings(&trek, "npm run prepare-notes", None);
        let thread = trek.quiet_thread(cx);
        let mut show = |for_board: bool| {
            let folder = trek.project.clone();
            trek.update(cx, |ws, cx| {
                let t = (ws.threads.iter_mut()).find(|t| t.id == thread);
                let t = t.expect("the thread");
                (t.agent, t.cwd, t.for_board) = (AgentId::ClaudeCode, Some(folder), for_board);
                ws.navigate(Route::Thread(thread.clone()), cx);
                cx.notify();
            });
            trek.render(cx);
            trek.render(cx);
            trek.visible(cx, "project-setup")
        };
        assert!(show(false));
        assert!(!show(true));
    });
}

/// A thread hears once that the setup is off, however often its session starts, and what a session
/// started again took with it.
#[test]
fn a_thread_is_told_once_and_told_what_stopped() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.quiet_thread(cx);
        let off = || AgentEvent::Notice(trek_i18n::said!("notice-project-config-off"));
        let server = BackgroundTask {
            id: "server".into(),
            kind: BackgroundKind::Shell,
            title: "npm run dev".into(),
            call: None,
            readable: false,
            stoppable: true,
        };
        let events = vec![off(), off(), AgentEvent::Background(vec![server])];
        trek.update(cx, |ws, cx| ws.apply_events(&id, events, cx));
        let events = vec![off(), AgentEvent::BackgroundGone];
        trek.update(cx, |ws, cx| ws.apply_events(&id, events, cx));
        let told: Vec<String> = (trek.items(cx, &id).iter())
            .filter_map(|i| match i {
                Item::Notice { text } => Some(text.shown().into_owned()),
                _ => None,
            })
            .collect();
        assert_eq!(told.len(), 2, "{told:?}");
        assert!(told[0].contains("is off until you allow it"), "{told:?}");
        assert_eq!(told[1], "npm run dev stopped with the session");
        trek.read(cx, |ws, _| assert!(ws.live[&id].background.is_empty()));
    });
}
