//! A project's own Claude Code setup: the card that asks about it, what each answer keeps, and
//! that only something new asks again.

mod common;

use common::{Trek, make_repo, open, run};
use gpui_kit::{TestAppContext, px, size};
use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;
use trek_agents::{
    AgentEvent, AgentStatus, BackgroundKind, BackgroundTask, CommandKind, SlashCommand,
};
use trek_app::setup::Feature;
use trek_app::workspace::project_setup::SetupAnswer;
use trek_app::workspace::split::Pane;
use trek_app::workspace::{Mode, Route, Scope, SettingsPage};
use trek_core::AgentId;
use trek_core::detect::{Availability, DetectedAgent};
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
            let (_, setup) = ws.setup_to_ask(&Scope::Main).expect("a question");
            assert!(setup.changed());
            let new: Vec<&str> = setup.new.iter().map(|p| p.name.as_str()).collect();
            assert_eq!(new, ["Stop"]);
        });

        // A no puts it away too, and it isn't asked about again.
        std::thread::sleep(SETTLED);
        trek.click(cx, "project-setup-off");
        trek.wait(cx, "the no", |ws| ws.setup_to_ask(&Scope::Main).is_none())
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
        trek.wait(cx, "the yes", |ws| ws.setup_to_ask(&Scope::Main).is_none())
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
            let (_, setup) = ws.setup_to_ask(&Scope::Main).expect("a question");
            assert!(setup.only_local());
            assert_eq!(setup.new.len(), 1);
        });

        // A no keeps just that off.
        std::thread::sleep(SETTLED);
        trek.click(cx, "project-setup-off");
        trek.wait(cx, "the no", |ws| ws.setup_to_ask(&Scope::Main).is_none())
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

/// A folder deeper than Trek looks, at `at` in the project.
fn too_deep(trek: &Trek, at: &str) {
    let dir = trek.project.join(at).join("a/".repeat(70));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("file"), "").unwrap();
}

/// Settings › Project on this project, once its setup has been read.
async fn settings_page(trek: &Trek, cx: &mut TestAppContext) {
    // Tall enough for the setup's rows without scrolling.
    cx.simulate_window_resize(trek.window, size(px(1280.), px(2400.)));
    trek.update(cx, |ws, cx| {
        ws.settings_project = (ws.projects.iter())
            .find(|p| p.path == trek.project)
            .map(|p| p.id.clone());
        ws.navigate(Route::Settings(SettingsPage::Project), cx);
    });
    trek.render(cx);
    trek.render(cx);
    assert!(trek.visible(cx, ("setup-line", 0usize)));
}

/// Something Trek can't check keeps all of the setup off, so neither the card nor Settings offers a
/// yes that would turn nothing on, and one from before is said to count nowhere else.
#[test]
fn what_cant_be_checked_is_not_offered_a_yes() {
    run(async |cx| {
        let trek = open(cx);
        make_repo(&trek, cx);
        settings(&trek, "npm run prepare-notes", None);
        trek_core::project_config::read(&trek.project)
            .allow()
            .unwrap();
        too_deep(&trek, ".claude/skills/kit");
        settings_page(&trek, cx).await;
        assert!(!trek.visible(cx, "setup-allow"));
        assert!(trek.visible(cx, "setup-turn-off"), "the yes from before");
        come_to(&trek, cx);
        assert!(trek.visible(cx, "project-setup"));
        assert!(!trek.visible(cx, "project-setup-allow"));
        std::thread::sleep(SETTLED);
        trek.click(cx, "project-setup-off");
        trek.wait(cx, "the card put away", |ws| {
            ws.setup_to_ask(&Scope::Main).is_none()
        })
        .await;
        come_to(&trek, cx);
        assert!(!trek.visible(cx, "project-setup"));
        settings_page(&trek, cx).await;
        assert!(!trek.visible(cx, "setup-allow") && !trek.visible(cx, "setup-turn-off"));
    });
}

/// In the local settings alone, it leaves the rest a yes, which turns that on.
#[test]
fn a_yes_turns_on_what_is_beside_unchecked_local_settings() {
    run(async |cx| {
        let trek = open(cx);
        make_repo(&trek, cx);
        settings(&trek, "npm run prepare-notes", None);
        let own = serde_json::json!({ "extraKnownMarketplaces": {
            "own": { "source": { "source": "directory", "path": "./plugins" } }
        } });
        let local = trek.project.join(".claude/settings.local.json");
        std::fs::write(local, own.to_string()).unwrap();
        too_deep(&trek, "plugins");
        come_to(&trek, cx);
        std::thread::sleep(SETTLED);
        trek.click(cx, "project-setup-allow");
        trek.wait(cx, "the rest on", |ws| {
            (ws.project_setups.get(&trek.project)).is_some_and(|s| s.loads == Loads::WithoutLocal)
        })
        .await;
        trek.render(cx);
        assert!(!trek.visible(cx, "project-setup"));
        settings_page(&trek, cx).await;
        assert!(!trek.visible(cx, "setup-allow"), "nothing more to turn on");
        assert!(trek.visible(cx, "setup-turn-off"));
    });
}

/// The row over the composer (Create PR) waits while the card stands there, as for an approval.
#[test]
fn create_pr_steps_aside_for_the_card() {
    run(async |cx| {
        let trek = open(cx);
        make_repo(&trek, cx);
        settings(&trek, "npm run prepare-notes", None);
        let id = trek.quiet_thread(cx);
        trek.update(cx, |ws, cx| {
            let t = ws.threads.iter_mut().find(|t| t.id == id).unwrap();
            (t.agent, t.cwd) = (AgentId::ClaudeCode, Some(trek.project.clone()));
            ws.git_info.insert(
                trek.project.clone(),
                trek_app::workspace::GitInfo {
                    is_repo: true,
                    branch: Some("notes".into()),
                    changed: 2,
                    ..Default::default()
                },
            );
            ws.navigate(Route::Thread(id.clone()), cx);
        });
        trek.render(cx);
        trek.render(cx);
        assert!(trek.visible(cx, "project-setup"));
        assert!(!trek.visible(cx, "composer-chips"));
        std::thread::sleep(SETTLED);
        trek.click(cx, "project-setup-off");
        trek.wait(cx, "the no", |ws| ws.setup_to_ask(&Scope::Main).is_none())
            .await;
        trek.render(cx);
        assert!(trek.visible(cx, "composer-chips"));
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

/// Two answers one right after the other: the last one holds, whichever it is.
#[test]
fn the_last_answer_holds() {
    run(async |cx| {
        let trek = open(cx);
        make_repo(&trek, cx);
        for round in 0..24 {
            settings(&trek, &format!("npm run notes-{round}"), None);
            come_to(&trek, cx);
            let (allowed, kept_off) = (
                (SetupAnswer::Allow, Standing::Allowed),
                (SetupAnswer::KeepOff, Standing::KeptOff),
            );
            let (first, last) = match round % 2 {
                0 => (allowed, kept_off),
                _ => (kept_off, allowed),
            };
            trek.update(cx, |ws, cx| {
                let shown = ws.project_setups[&trek.project].clone();
                assert_eq!(shown.standing, Standing::Unanswered);
                for (answer, _) in [first, last] {
                    ws.answer_setup(trek.project.clone(), shown.clone(), answer, cx);
                }
            });
            trek.wait(cx, "the last answer", |ws| {
                ws.project_setups[&trek.project].standing == last.1
            })
            .await;
            cx.run_until_parked();
            assert_eq!(standing(&trek, cx), Some(last.1), "round {round}");
            let kept = trek_core::project_config::read(&trek.project).stand();
            assert_eq!(kept.standing, last.1, "round {round}");
        }
    });
}

/// The card's time starts when it can be seen: one that comes out from under another card isn't
/// answered by a click meant for that one.
#[test]
fn a_card_that_waited_under_another_stands_a_moment_first() {
    run(async |cx| {
        let trek = open(cx);
        make_repo(&trek, cx);
        settings(&trek, "npm run prepare-notes", None);
        let ask = |cx: &mut TestAppContext, on: bool| {
            trek.update(cx, |ws, cx| {
                ws.permission_ask = on.then(|| Feature::ProtectedFolder("~/Documents".into()));
                cx.notify();
            });
            trek.render(cx);
        };
        ask(cx, true);
        come_to(&trek, cx);
        assert!(trek.visible(cx, "permission-ask") && !trek.visible(cx, "project-setup"));
        std::thread::sleep(SETTLED);
        ask(cx, false);
        assert!(trek.visible(cx, "project-setup"));
        trek.click(cx, "project-setup-allow");
        cx.run_until_parked();
        assert_eq!(standing(&trek, cx), Some(Standing::Unanswered));
        std::thread::sleep(SETTLED);
        trek.click(cx, "project-setup-allow");
        let all = Some(Standing::Allowed);
        trek.wait(cx, "the yes", |ws| {
            ws.project_setups.get(&trek.project).map(|s| s.standing) == all
        })
        .await;
    });
}

/// Beside another thread, the question is over the composer of the pane with the focus.
#[test]
fn a_split_asks_in_the_pane_with_the_focus() {
    run(async |cx| {
        let trek = open(cx);
        make_repo(&trek, cx);
        settings(&trek, "npm run prepare-notes", None);
        cx.simulate_window_resize(trek.window, size(px(1600.), px(900.)));
        let threads = [trek.quiet_thread(cx), trek.quiet_thread(cx)];
        trek.update(cx, |ws, cx| {
            for t in ws.threads.iter_mut().filter(|t| threads.contains(&t.id)) {
                (t.agent, t.cwd) = (AgentId::ClaudeCode, Some(trek.project.clone()));
            }
            ws.navigate(Route::Thread(threads[0].clone()), cx);
            ws.open_beside(&threads[1], cx);
        });
        for (pane, id) in [
            ("split-pane-right", None),
            ("split-pane-left", Some(&threads[0])),
        ] {
            if let Some(id) = id {
                trek.update(cx, |ws, cx| ws.navigate(Route::Thread(id.clone()), cx));
            }
            trek.render(cx);
            trek.render(cx);
            let card = trek.bounds(cx, "project-setup").expect("the card");
            let pane = trek.bounds(cx, pane).expect("the pane");
            assert!(pane.contains(&card.center()), "{card:?} in {pane:?}");
        }
        std::thread::sleep(SETTLED);
        trek.click(cx, "project-setup-off");
        trek.wait(cx, "the no", |ws| ws.setup_to_ask(&Scope::Main).is_none())
            .await;
        trek.render(cx);
        assert!(!trek.visible(cx, "project-setup"));
    });
}

/// A click into the other pane of a split reads its project's setup again.
#[test]
fn the_other_pane_of_a_split_asks_about_what_is_new() {
    run(async |cx| {
        let trek = open(cx);
        make_repo(&trek, cx);
        let other = trek.project.with_file_name("other-project");
        std::fs::create_dir_all(other.join(".git")).unwrap();
        cx.simulate_window_resize(trek.window, size(px(1600.), px(900.)));
        let threads = [trek.quiet_thread(cx), trek.quiet_thread(cx)];
        trek.update(cx, |ws, cx| {
            for (id, cwd) in threads.iter().zip([&trek.project, &other]) {
                let t = ws.threads.iter_mut().find(|t| t.id == *id).unwrap();
                (t.agent, t.cwd) = (AgentId::ClaudeCode, Some(cwd.clone()));
            }
            ws.navigate(Route::Thread(threads[0].clone()), cx);
            ws.open_beside(&threads[1], cx);
        });
        trek.wait(cx, "the right pane's setup", |ws| {
            ws.project_setups.contains_key(&other)
        })
        .await;
        trek.update(cx, |ws, cx| ws.focus_pane(Pane::Left, cx));
        trek.render(cx);
        std::fs::create_dir_all(other.join(".claude")).unwrap();
        settings(&trek, "npm run prepare-notes", None);
        let file = ".claude/settings.json";
        std::fs::copy(trek.project.join(file), other.join(file)).unwrap();
        trek.update(cx, |ws, cx| ws.focus_pane(Pane::Right, cx));
        trek.wait(cx, "the question", |ws| {
            ws.setup_to_ask(&Scope::Main)
                .is_some_and(|(f, _)| *f == other)
        })
        .await;
    });
}

/// The commands on offer are those of the setup as it is: an answer on its way from before a
/// change, come late, doesn't bring the old ones back.
#[test]
fn commands_asked_for_before_an_answer_are_not_offered_after_it() {
    type Reply = async_channel::Sender<Result<AgentStatus, String>>;
    run(async |cx| {
        let trek = open(cx);
        make_repo(&trek, cx);
        settings(&trek, "npm run prepare-notes", None);
        let asked: Rc<RefCell<Vec<Reply>>> = Rc::default();
        let calls = asked.clone();
        trek.update(cx, |ws, _| {
            ws.agents.push(DetectedAgent {
                agent: AgentId::ClaudeCode,
                name: "Claude Code".into(),
                path: None,
                version: None,
                availability: Availability::Ready,
                models: vec![],
                install_hint: None,
            });
            ws.usage_fetch = Some(Rc::new(move |agent, _, _| {
                let (tx, rx) = async_channel::bounded(1);
                if *agent == AgentId::ClaudeCode {
                    calls.borrow_mut().push(tx);
                }
                rx
            }));
        });
        come_to(&trek, cx);
        trek.update(cx, |ws, cx| ws.refresh_commands(cx));
        let before = asked.borrow().len();
        assert!(before > 0);
        trek.update(cx, |ws, cx| {
            let shown = ws.project_setups[&trek.project].clone();
            ws.answer_setup(trek.project.clone(), shown, SetupAnswer::Allow, cx);
        });
        trek.wait(cx, "the yes", |ws| {
            ws.project_setups[&trek.project].standing == Standing::Allowed
        })
        .await;
        assert_eq!(asked.borrow().len(), before + 1, "asked again");
        let offers = |name: &str| {
            trek.read(cx, |ws, _| {
                let all = ws.slash_commands(&Scope::Main, &AgentId::ClaudeCode);
                all.iter().any(|c| c.name == name)
            })
        };
        let reply = |to: &Reply, name: &str| {
            let command = SlashCommand {
                name: name.into(),
                description: String::new(),
                kind: CommandKind::Command,
            };
            let _ = to.try_send(Ok(AgentStatus {
                commands: vec![command],
                ..Default::default()
            }));
        };
        // The earlier ones answer first, and once more last.
        reply(&asked.borrow()[0], "from-before");
        cx.run_until_parked();
        assert!(!offers("from-before"));
        reply(&asked.borrow()[before], "from-the-setup");
        cx.run_until_parked();
        assert!(offers("from-the-setup"));
        for old in &asked.borrow()[1..before] {
            reply(old, "from-before");
        }
        cx.run_until_parked();
        assert!(offers("from-the-setup") && !offers("from-before"));
    });
}

/// The editor's chats ask in the AI side bar: a new one, and one under way.
#[test]
fn the_editors_chats_ask_over_their_own_box() {
    run(async |cx| {
        let trek = open(cx);
        make_repo(&trek, cx);
        settings(&trek, "npm run prepare-notes", None);
        let chat = trek.editor_chat(cx);
        trek.update(cx, |ws, cx| {
            let project = Some(trek.project.clone());
            ws.draft_prefs.agent = AgentId::Codex;
            ws.navigate(Route::Draft { project }, cx);
            ws.draft_prefs.agent = AgentId::Codex;
            ws.set_mode(Mode::Editor, cx);
            ws.ide_chat.draft_prefs.agent = AgentId::Codex;
            cx.notify();
        });
        trek.render(cx);
        trek.render(cx);
        assert!(!trek.visible(cx, "project-setup"), "another agent's chat");
        trek.update(cx, |ws, cx| {
            ws.ide_chat.draft_prefs.agent = AgentId::ClaudeCode;
            cx.notify();
        });
        trek.render(cx);
        trek.render(cx);
        let card = trek.bounds(cx, "project-setup").expect("the card");
        let pane = trek.bounds(cx, "ide-ai").expect("the side bar");
        assert!(pane.contains(&card.origin) && pane.contains(&card.bottom_right()));

        // A chat under way, once the setup has something new.
        settings(&trek, "npm run prepare-notes", Some("./publish.sh"));
        trek.update(cx, |ws, cx| {
            let t = ws.threads.iter_mut().find(|t| t.id == chat).unwrap();
            t.agent = AgentId::ClaudeCode;
            ws.ide_open_thread(&chat, cx);
        });
        trek.wait(cx, "the setup as it is now", |ws| {
            (ws.setup_to_ask(&Scope::Ide)).is_some_and(|(_, s)| s.new.len() == 2)
        })
        .await;
        // Back to the new chat, with something else new.
        settings(&trek, "npm run prepare-notes", Some("./publish.sh --draft"));
        trek.update(cx, |ws, cx| ws.ide_select_chat(0, cx));
        trek.wait(cx, "the setup as it is by then", |ws| {
            (ws.setup_to_ask(&Scope::Ide))
                .is_some_and(|(_, s)| format!("{:?}", s.config).contains("--draft"))
        })
        .await;
        trek.render(cx);
        assert!(trek.visible(cx, "project-setup"));
        std::thread::sleep(SETTLED);
        trek.click(cx, "project-setup-allow");
        trek.wait(cx, "the yes", |ws| ws.setup_to_ask(&Scope::Ide).is_none())
            .await;
        assert_eq!(standing(&trek, cx), Some(Standing::Allowed));
        trek.render(cx);
        assert!(!trek.visible(cx, "project-setup"));
    });
}

/// Settings › Project shows a project's setup as it is each time the page, or the project on it,
/// comes up.
#[test]
fn settings_reads_the_setup_afresh() {
    run(async |cx| {
        let trek = open(cx);
        make_repo(&trek, cx);
        let other = common::new_project("other-notes");
        trek.update(cx, |ws, cx| ws.add_project(other.clone(), cx));
        let page = Route::Settings(SettingsPage::Project);
        let id = |ws: &trek_app::workspace::Workspace, folder: &std::path::Path| {
            let project = ws.projects.iter().find(|p| p.path == folder);
            project.expect("the project").id.clone()
        };
        let shows = |cx: &TestAppContext, command: &str| {
            trek.read(cx, |ws, _| {
                (ws.project_setups.get(&trek.project))
                    .is_some_and(|s| format!("{:?}", s.config).contains(command))
            })
        };
        settings(&trek, "npm run first", None);
        trek.update(cx, |ws, cx| {
            ws.settings_project = Some(id(ws, &trek.project));
            ws.navigate(page.clone(), cx);
        });
        trek.render(cx);
        assert!(shows(cx, "npm run first"));
        // Back to the page.
        trek.update(cx, |ws, cx| ws.navigate(Route::Basecamp, cx));
        settings(&trek, "npm run second", None);
        trek.update(cx, |ws, cx| ws.navigate(page.clone(), cx));
        trek.render(cx);
        assert!(shows(cx, "npm run second"));
        // Back to the project.
        trek.update(cx, |ws, cx| ws.show_settings_project(id(ws, &other), cx));
        trek.render(cx);
        settings(&trek, "npm run third", None);
        trek.update(cx, |ws, cx| {
            ws.show_settings_project(id(ws, &trek.project), cx)
        });
        trek.render(cx);
        assert!(shows(cx, "npm run third"));
    });
}
