//! Agent CLI updates: the sidebar's card and Settings > Agents, updates that wait for the agent's
//! running turns, failures with their output, and "Update all". The check itself is
//! `trek_core::agent_update`'s (recorded feeds there); here the found versions are set up
//! directly and updates run through a fake runner, so nothing is installed or fetched.

mod common;

use common::{Trek, mock, open, open_with, run};
use gpui_kit::TestAppContext;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use trek_app::agent_updates::{Job, Runner};
use trek_app::workspace::{Route, SettingsPage, UpdateStatus};
use trek_core::agent_update::{AgentVersion, Outcome, mock_versions};
use trek_core::settings::{FollowUp, ThemeChoice};
use trek_core::types::RunState;

/// MonoCode's three (Codex, OpenCode, Pi) and the mock agent itself, so a thread can be mid-turn
/// in an agent with an update out. Pi's update fails; the rest reach their latest version.
fn found(trek: &Trek, cx: &mut TestAppContext) -> Arc<AtomicUsize> {
    let runs = Arc::new(AtomicUsize::new(0));
    let counted = runs.clone();
    trek.update(cx, |ws, cx| {
        let mut found = mock_versions();
        let row = trek_app::agent_updates::mock_agent_row();
        assert_eq!(row.agent, mock().key());
        found.push(row);
        let u = &mut ws.agent_updates;
        u.found = found;
        u.checked_at = trek_core::store::now_ms();
        u.runner = Runner::Fake(Arc::new(move |v: &AgentVersion| {
            counted.fetch_add(1, Ordering::SeqCst);
            match v.id.as_str() {
                "pi" => Outcome::Failed { summary: "npm install -g @earendil-works/pi-coding-agent@latest stopped with code 243.".into(), output: "npm error code EACCES\nnpm error path /usr/local/lib/node_modules".into() },
                _ => Outcome::Updated { version: v.latest.clone().unwrap(), output: format!("updated {}", v.name) },
            }
        }));
        cx.notify();
    });
    trek.render(cx);
    runs
}

fn job(trek: &Trek, cx: &TestAppContext, agent: &str) -> Option<Job> {
    trek.read(cx, |ws, _| ws.agent_updates.job(agent).cloned())
}

#[test]
fn the_sidebar_card_updates_an_agent_and_shows_a_failure_with_its_output() {
    run(async |cx| {
        let trek = open(cx);
        assert!(
            !trek.visible(cx, "agent-updates"),
            "no pill while nothing's out"
        );
        found(&trek, cx);
        assert!(trek.visible(cx, "agent-updates"));
        trek.click(cx, "agent-updates");
        trek.render(cx);
        assert!(trek.visible(cx, "agent-updates-card"));
        for agent in ["codex", "opencode", "pi", "mock"] {
            assert!(
                trek.visible(
                    cx,
                    gpui_kit::SharedString::from(format!("agent-update-row-{agent}"))
                ),
                "{agent}"
            );
        }
        trek.click(cx, "agent-update-codex");
        trek.wait(cx, "Codex to update", |ws| {
            matches!(ws.agent_updates.job("codex"), Some(Job::Updated { .. }))
        })
        .await;
        trek.render(cx);
        assert!(trek.visible(cx, "agent-updated-codex"));
        assert_eq!(trek.read(cx, |ws, _| ws.agent_updates.pending()), 3);
        assert_eq!(
            job(&trek, cx, "codex"),
            Some(Job::Updated {
                from: Some("0.159.2".into()),
                to: "0.160.0".into(),
                output: "updated Codex".into()
            })
        );
        // Cached at its new version: the next launch doesn't offer it again.
        let cached = trek_core::agent_update::Snapshot::load();
        assert_eq!(
            cached
                .agents
                .iter()
                .find(|v| v.id == "codex")
                .and_then(|v| v.installed.as_deref()),
            Some("0.160.0")
        );

        // A failure says why, keeps what the command printed one click away, and can be retried.
        trek.click(cx, "agent-update-pi");
        trek.wait(cx, "Pi's update to fail", |ws| {
            matches!(ws.agent_updates.job("pi"), Some(Job::Failed { .. }))
        })
        .await;
        trek.render(cx);
        assert!(trek.visible(cx, "agent-update-pi"), "Retry");
        assert!(!trek.visible(cx, "agent-update-log-pi"));
        trek.click(cx, "agent-update-output-pi");
        trek.render(cx);
        assert!(trek.visible(cx, "agent-update-log-pi"));
        // In Paper too.
        cx.update(|cx| trek_app::apply_theme(ThemeChoice::Paper, None, cx));
        trek.render(cx);
        assert!(trek.visible(cx, "agent-update-log-pi"));
        assert!(trek.visible(cx, "agent-updated-codex"));
    });
}

#[test]
fn an_update_waits_for_its_agents_running_turn() {
    run(async |cx| {
        let trek = open(cx);
        let runs = found(&trek, cx);
        // Running through the checks below: a loaded runner can take seconds to reach them.
        let id = trek.send(cx, "mock:long 8s");
        let tid = id.clone();
        trek.wait(cx, "the turn to start", |ws| ws.turn_running(&tid))
            .await;
        trek.update(cx, |ws, cx| ws.update_agent("mock", cx));
        assert_eq!(job(&trek, cx, "mock"), Some(Job::Queued));
        // The card says it's waiting for the turn.
        trek.click(cx, "agent-updates");
        trek.render(cx);
        assert!(trek.visible(cx, "agent-update-waiting-mock"));
        // Other agents don't wait on it.
        trek.update(cx, |ws, cx| ws.update_agent("opencode", cx));
        trek.wait(cx, "OpenCode to update", |ws| {
            matches!(ws.agent_updates.job("opencode"), Some(Job::Updated { .. }))
        })
        .await;
        assert_eq!(runs.load(Ordering::SeqCst), 1, "only OpenCode ran");
        assert!(trek.read(cx, |ws, _| ws.turn_running(&id)));
        assert_eq!(job(&trek, cx, "mock"), Some(Job::Queued));
        // The turn ends: the mock agent's update goes.
        trek.wait(cx, "the mock agent to update", |ws| {
            matches!(ws.agent_updates.job("mock"), Some(Job::Updated { .. }))
        })
        .await;
        assert!(trek.read(cx, |ws, _| !ws.turn_running(&id)));
        assert_eq!(runs.load(Ordering::SeqCst), 2);
        // Its idle session was shut down as the update started: the next message starts the
        // updated CLI.
        assert!(trek.read(cx, |ws, _| ws.live[&id].commands.is_none()));
    });
}

#[test]
fn settings_has_the_switch_the_updates_and_update_all() {
    run(async |cx| {
        let trek = open(cx);
        found(&trek, cx);
        trek.update(cx, |ws, cx| {
            ws.navigate(Route::Settings(SettingsPage::Agents), cx)
        });
        trek.render(cx);
        assert!(
            trek.visible(cx, "agents-update-count"),
            "a count beside Agents in the nav"
        );
        assert!(trek.visible(cx, "agent-update-row-codex"));
        assert!(trek.read(cx, |ws, _| ws.settings.updates.check_agents));
        trek.click(cx, "agent-updates-auto");
        assert!(!trek.read(cx, |ws, _| ws.settings.updates.check_agents));
        assert!(
            !trek.read(cx, |ws, _| ws
                .agent_updates
                .due(ws.settings.updates.check_agents, i64::MAX)),
            "no background checks while off"
        );
        // Nor badges for what the last check found: nothing would refresh them. The page still lists it.
        trek.render(cx);
        assert!(!trek.visible(cx, "agents-update-count"));
        assert!(!trek.visible(cx, "agent-updates"), "no sidebar pill");
        assert!(trek.visible(cx, "agent-update-row-codex"));
        // Update all: one after another, each to its end.
        trek.click(cx, "agent-updates-all");
        trek.wait(cx, "every update to finish", |ws| {
            ws.agent_updates.found.iter().all(|v| {
                matches!(
                    ws.agent_updates.job(&v.id),
                    Some(Job::Updated { .. } | Job::Failed { .. })
                )
            })
        })
        .await;
        trek.render(cx);
        assert_eq!(
            trek.read(cx, |ws, _| ws.agent_updates.pending()),
            1,
            "Pi failed; the rest are in"
        );
        assert!(trek.visible(cx, "agent-update-pi"), "Retry");
        assert!(
            trek.visible(cx, "agent-updates-all"),
            "one left to retry: still there for it"
        );
        trek.update(cx, |ws, _| {
            ws.agent_updates.runner = Runner::Fake(Arc::new(|v: &AgentVersion| Outcome::Updated {
                version: v.latest.clone().unwrap(),
                output: String::new(),
            }))
        });
        trek.click(cx, "agent-updates-all");
        trek.wait(cx, "Pi to update", |ws| {
            matches!(ws.agent_updates.job("pi"), Some(Job::Updated { .. }))
        })
        .await;
        trek.render(cx);
        assert!(
            !trek.visible(cx, "agent-updates-all"),
            "nothing left to update all of"
        );
    });
}

#[test]
fn update_all_runs_the_updates_windows_asks_for_too_last_and_together() {
    run(async |cx| {
        let trek = open(cx);
        found(&trek, cx);
        let batches = Arc::new(std::sync::Mutex::new(Vec::<Vec<String>>::new()));
        // OpenCode installed with Chocolatey and Codex machine-wide with WinGet: both upgrade as
        // an administrator. Listed first, they still go last, in one script (one prompt).
        let admin =
            |of: &AgentVersion, id: &str, command: trek_core::agent_update::UpdateCommand| {
                AgentVersion {
                    id: id.into(),
                    command: Some(command.as_admin()),
                    ..of.clone()
                }
            };
        trek.update(cx, |ws, cx| {
            let u = &mut ws.agent_updates;
            let opencode = u
                .found
                .iter()
                .find(|v| v.id == "opencode")
                .cloned()
                .unwrap();
            let codex = u.found.iter().find(|v| v.id == "codex").cloned().unwrap();
            u.found.insert(
                0,
                admin(
                    &opencode,
                    "opencode-choco",
                    trek_core::agent_update::UpdateCommand::new(
                        "choco",
                        &["upgrade", "opencode", "-y"],
                    ),
                ),
            );
            u.found.insert(
                1,
                admin(
                    &codex,
                    "codex-winget",
                    trek_core::agent_update::UpdateCommand::new(
                        "winget",
                        &["upgrade", "--id", "OpenAI.Codex"],
                    ),
                ),
            );
            u.runner = Runner::Recorded(batches.clone());
            cx.notify();
        });
        trek.click(cx, "agent-updates");
        trek.render(cx);
        // An Update button like the others' (no command to copy).
        assert!(trek.visible(cx, "agent-update-row-opencode-choco"));
        assert!(trek.visible(cx, "agent-update-opencode-choco"));
        assert!(!trek.visible(cx, "agent-update-copy-opencode-choco"));
        trek.click(cx, "agent-updates-all");
        trek.wait(cx, "every update to finish", |ws| {
            ws.agent_updates
                .found
                .iter()
                .all(|v| matches!(ws.agent_updates.job(&v.id), Some(Job::Updated { .. })))
        })
        .await;
        let batches = batches.lock().unwrap().clone();
        assert_eq!(
            batches,
            [
                vec!["codex"],
                vec!["opencode"],
                vec!["pi"],
                vec!["mock"],
                vec!["opencode-choco", "codex-winget"]
            ]
        );
        trek.render(cx);
        assert!(
            trek.visible(cx, "agent-updated-opencode-choco")
                && trek.visible(cx, "agent-updated-codex-winget")
        );
        assert!(!trek.visible(cx, "agent-updates-all"), "nothing left");
    });
}

#[test]
fn a_declined_prompt_is_said_in_words_and_can_be_retried() {
    run(async |cx| {
        let trek = open(cx);
        found(&trek, cx);
        trek.update(cx, |ws, cx| {
            let u = &mut ws.agent_updates;
            for v in u.found.iter_mut().filter(|v| v.id == "opencode") {
                v.command = v.command.take().map(|c| c.as_admin());
            }
            u.runner = Runner::Fake(Arc::new(|_: &AgentVersion| Outcome::Failed {
                summary: trek_core::agent_update::declined(),
                output: String::new(),
            }));
            ws.update_agent("opencode", cx);
        });
        trek.wait(cx, "OpenCode's update to fail", |ws| {
            matches!(ws.agent_updates.job("opencode"), Some(Job::Failed { .. }))
        })
        .await;
        assert_eq!(
            job(&trek, cx, "opencode"),
            Some(Job::Failed {
                summary: trek_core::agent_update::declined(),
                output: String::new()
            })
        );
        trek.click(cx, "agent-updates");
        trek.render(cx);
        assert!(trek.visible(cx, "agent-update-opencode"), "Retry");
    });
}

#[test]
fn while_an_agent_updates_no_session_of_it_starts_and_messages_wait() {
    run(async |cx| {
        let trek = open(cx);
        found(&trek, cx);
        let (release, gate) = async_channel::bounded::<()>(1);
        trek.update(cx, |ws, _| ws.agent_updates.runner = Runner::Gated(gate));
        let id = trek.send(cx, "hello");
        trek.wait_done(cx, &id, RunState::Idle).await;
        assert!(
            trek.read(cx, |ws, _| ws.live[&id].commands.is_some()),
            "an idle session"
        );

        // It starts at once (nothing's running) and the idle session goes before the files change.
        trek.update(cx, |ws, cx| ws.update_agent("mock", cx));
        assert_eq!(job(&trek, cx, "mock"), Some(Job::Running));
        assert!(trek.read(cx, |ws, _| ws.agent_updating(&mock().key())
            && ws.live[&id].commands.is_none()));
        assert!(
            trek.read(cx, |ws, _| ws.work_in_flight()),
            "Trek doesn't restart over it"
        );

        // A message waits, and no session starts for it, nor ahead of it.
        trek.update(cx, |ws, cx| {
            ws.send_to(&id, "after the update".into(), vec![], cx)
        });
        trek.update(cx, |ws, cx| ws.warm_up(cx));
        trek.render(cx);
        assert!(trek.read(cx, |ws, _| !ws.turn_running(&id)
            && ws.live[&id].commands.is_none()
            && ws.queued(&id) == 1));
        assert!(
            trek.visible(cx, "composer-agent-updating"),
            "the composer says why"
        );

        // Done: the message goes, to a session of the new version.
        release.send(()).await.unwrap();
        trek.wait(cx, "the update to finish", |ws| {
            matches!(ws.agent_updates.job("mock"), Some(Job::Updated { .. }))
        })
        .await;
        trek.wait_done(cx, &id, RunState::Idle).await;
        assert!(trek.read(cx, |ws, _| ws.queued(&id) == 0
            && !ws.agent_updating(&mock().key())));
        assert!(trek.items(cx, &id).iter().any(
            |i| matches!(i, trek_core::store::Item::User { text, .. } if text == "after the update")
        ));
        assert!(
            trek.answers(cx, &id).lines().count() >= 2,
            "both turns answered: {}",
            trek.answers(cx, &id)
        );
        trek.render(cx);
        assert!(!trek.visible(cx, "composer-agent-updating"));
    });
}

#[test]
fn a_first_message_waiting_for_its_worktree_goes_once_an_update_that_started_meanwhile_ends() {
    run(async |cx| {
        let trek = open(cx);
        found(&trek, cx);
        common::make_repo(&trek, cx);
        common::use_worktree(&trek, cx);
        let (release, gate) = async_channel::bounded::<()>(1);
        trek.update(cx, |ws, _| ws.agent_updates.runner = Runner::Gated(gate));
        // The message waits for its worktree; before that's made, the agent's update starts
        // (no turn of it is running).
        trek.ws.update(cx, |ws, cx| {
            ws.send("hello".into(), vec![], cx);
            ws.update_agent("mock", cx);
        });
        let id = trek.thread_id(cx);
        assert_eq!(job(&trek, cx, "mock"), Some(Job::Running));
        let tid = id.clone();
        trek.wait(cx, "the worktree", move |ws| !ws.live[&tid].preparing)
            .await;
        assert_eq!(
            trek.read(cx, |ws, _| ws.queued(&id)),
            1,
            "held for the update"
        );
        assert!(trek.read(cx, |ws, _| !ws.turn_running(&id)));
        release.send(()).await.unwrap();
        trek.wait(cx, "the update to finish", |ws| {
            matches!(ws.agent_updates.job("mock"), Some(Job::Updated { .. }))
        })
        .await;
        trek.wait_done(cx, &id, RunState::Idle).await;
        assert_eq!(trek.read(cx, |ws, _| ws.queued(&id)), 0);
        assert!(!trek.answers(cx, &id).is_empty(), "the agent answered it");
    });
}

#[test]
fn follow_ups_a_failed_turn_left_queued_arent_sent_by_an_update() {
    use trek_agents::AgentEvent;
    run(async |cx| {
        let trek = open_with(cx, |s| s.general.follow_up = FollowUp::Queue);
        found(&trek, cx);
        let id = trek.quiet_thread(cx);
        trek.update(cx, |ws, cx| {
            ws.apply_events(&id, vec![AgentEvent::TextDelta("Working on it".into())], cx)
        });
        trek.update(cx, |ws, _| {
            ws.live
                .get_mut(&id)
                .unwrap()
                .queued
                .push(trek_core::queue::Queued::new("stale follow-up", vec![]))
        });
        // Its turn fails off screen: the follow-up waits to be handed back, not sent.
        let project = trek.project.clone();
        trek.update(cx, |ws, cx| {
            ws.navigate(
                Route::Draft {
                    project: Some(project),
                },
                cx,
            )
        });
        trek.update(cx, |ws, cx| {
            ws.apply_events(
                &id,
                vec![AgentEvent::TurnComplete {
                    error: Some("boom".into()),
                }],
                cx,
            )
        });
        assert_eq!(trek.read(cx, |ws, _| ws.queued(&id)), 1);
        let before = trek.items(cx, &id).len();
        trek.update(cx, |ws, cx| ws.update_agent("mock", cx));
        trek.wait(cx, "the mock agent to update", |ws| {
            matches!(ws.agent_updates.job("mock"), Some(Job::Updated { .. }))
        })
        .await;
        assert_eq!(
            trek.read(cx, |ws, _| ws.queued(&id)),
            1,
            "still the user's to have back"
        );
        assert_eq!(
            trek.items(cx, &id).len(),
            before,
            "nothing went to the agent"
        );
        trek.update(cx, |ws, cx| ws.navigate(Route::Thread(id.clone()), cx));
        assert_eq!(trek.composer_text(cx), "stale follow-up");
    });
}

#[test]
fn a_message_sent_during_an_update_goes_without_the_follow_up_a_failed_turn_left() {
    use trek_agents::AgentEvent;
    use trek_core::store::Item;
    run(async |cx| {
        let trek = open_with(cx, |s| s.general.follow_up = FollowUp::Queue);
        found(&trek, cx);
        let (release, gate) = async_channel::bounded::<()>(1);
        trek.update(cx, |ws, _| ws.agent_updates.runner = Runner::Gated(gate));
        let id = trek.quiet_thread(cx);
        trek.update(cx, |ws, cx| {
            ws.apply_events(&id, vec![AgentEvent::TextDelta("Working on it".into())], cx)
        });
        trek.update(cx, |ws, _| {
            ws.live
                .get_mut(&id)
                .unwrap()
                .queued
                .push(trek_core::queue::Queued::new("stale follow-up", vec![]))
        });
        let project = trek.project.clone();
        trek.update(cx, |ws, cx| {
            ws.navigate(
                Route::Draft {
                    project: Some(project),
                },
                cx,
            )
        });
        trek.update(cx, |ws, cx| {
            ws.apply_events(
                &id,
                vec![AgentEvent::TurnComplete {
                    error: Some("boom".into()),
                }],
                cx,
            )
        });
        trek.update(cx, |ws, cx| ws.update_agent("mock", cx));
        assert_eq!(job(&trek, cx, "mock"), Some(Job::Running));
        // Opened while the agent updates: the left-over follow-up comes back to the composer.
        trek.update(cx, |ws, cx| ws.navigate(Route::Thread(id.clone()), cx));
        trek.render(cx);
        assert_eq!(trek.composer_text(cx), "stale follow-up");
        // The user writes something new instead; it waits for the update, and only it goes.
        trek.update(cx, |ws, cx| {
            ws.send_to(&id, "something new instead".into(), vec![], cx)
        });
        assert_eq!(
            trek.read(cx, |ws, _| ws.live[&id]
                .queued
                .iter()
                .map(|q| q.text.clone())
                .collect::<Vec<_>>()),
            ["something new instead"]
        );
        release.send(()).await.unwrap();
        trek.wait(cx, "the update to finish", |ws| {
            matches!(ws.agent_updates.job("mock"), Some(Job::Updated { .. }))
        })
        .await;
        trek.wait_done(cx, &id, RunState::Idle).await;
        let users: Vec<String> = trek
            .items(cx, &id)
            .into_iter()
            .filter_map(|i| {
                if let Item::User { text, .. } = i {
                    Some(text)
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(users, ["something new instead"]);
        assert_eq!(trek.read(cx, |ws, _| ws.queued(&id)), 0);
    });
}

#[test]
fn a_message_sent_off_screen_during_an_update_goes_without_the_follow_up_a_failed_turn_left() {
    use trek_agents::AgentEvent;
    use trek_core::store::Item;
    run(async |cx| {
        let trek = open_with(cx, |s| s.general.follow_up = FollowUp::Queue);
        found(&trek, cx);
        let (release, gate) = async_channel::bounded::<()>(1);
        trek.update(cx, |ws, _| ws.agent_updates.runner = Runner::Gated(gate));
        let id = trek.quiet_thread(cx);
        trek.update(cx, |ws, cx| {
            ws.apply_events(&id, vec![AgentEvent::TextDelta("Working on it".into())], cx)
        });
        trek.update(cx, |ws, _| {
            ws.live
                .get_mut(&id)
                .unwrap()
                .queued
                .push(trek_core::queue::Queued::new("stale follow-up", vec![]))
        });
        let project = trek.project.clone();
        trek.update(cx, |ws, cx| {
            ws.navigate(
                Route::Draft {
                    project: Some(project),
                },
                cx,
            )
        });
        trek.update(cx, |ws, cx| {
            ws.apply_events(
                &id,
                vec![AgentEvent::TurnComplete {
                    error: Some("boom".into()),
                }],
                cx,
            )
        });
        trek.update(cx, |ws, cx| ws.update_agent("mock", cx));
        // A message reaches it while it's off screen (not from its composer).
        trek.update(cx, |ws, cx| {
            ws.send_to(&id, "something new instead".into(), vec![], cx)
        });
        release.send(()).await.unwrap();
        trek.wait(cx, "the update to finish", |ws| {
            matches!(ws.agent_updates.job("mock"), Some(Job::Updated { .. }))
        })
        .await;
        trek.wait_done(cx, &id, RunState::Idle).await;
        let users: Vec<String> = trek
            .items(cx, &id)
            .into_iter()
            .filter_map(|i| {
                if let Item::User { text, .. } = i {
                    Some(text)
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(
            users,
            ["something new instead"],
            "the left-over follow-up isn't sent"
        );
        // It's still the user's to have back.
        trek.update(cx, |ws, cx| ws.navigate(Route::Thread(id.clone()), cx));
        trek.render(cx);
        assert_eq!(trek.composer_text(cx), "stale follow-up");
    });
}

#[test]
fn a_check_that_lands_mid_update_doesnt_strand_it() {
    run(async |cx| {
        let trek = open(cx);
        found(&trek, cx);
        let (release, gate) = async_channel::bounded::<()>(1);
        trek.update(cx, |ws, _| ws.agent_updates.runner = Runner::Gated(gate));
        trek.update(cx, |ws, cx| ws.update_agent("codex", cx));
        trek.update(cx, |ws, cx| ws.update_agent("opencode", cx));
        assert_eq!(job(&trek, cx, "codex"), Some(Job::Running));
        // A check comes back while Codex's binary is being swapped: no Codex in it, nor (now
        // uninstalled) OpenCode.
        trek.update(cx, |ws, _| {
            let fresh = ws
                .agent_updates
                .found
                .iter()
                .filter(|v| v.id != "codex" && v.id != "opencode")
                .cloned()
                .collect();
            ws.agent_updates.checked(fresh, trek_core::store::now_ms());
        });
        assert!(
            trek.read(cx, |ws, _| ws
                .agent_updates
                .found
                .iter()
                .any(|v| v.id == "codex")),
            "its row stays while it runs"
        );
        assert_eq!(job(&trek, cx, "opencode"), None, "nothing left to update");
        release.send(()).await.unwrap();
        trek.wait(cx, "Codex to update", |ws| {
            matches!(ws.agent_updates.job("codex"), Some(Job::Updated { .. }))
        })
        .await;
        assert!(trek.read(cx, |ws, _| !ws.agent_updates.running()
            && !ws.work_in_flight()));
        // Later updates still go.
        release.send(()).await.unwrap();
        trek.update(cx, |ws, cx| ws.update_agent("mock", cx));
        trek.wait(cx, "the mock agent to update", |ws| {
            matches!(ws.agent_updates.job("mock"), Some(Job::Updated { .. }))
        })
        .await;
    });
}

#[test]
fn titles_wait_while_claude_code_updates() {
    run(async |cx| {
        let trek = open(cx);
        found(&trek, cx);
        let (release, gate) = async_channel::bounded::<()>(1);
        trek.update(cx, |ws, _| {
            let mut claude = trek_app::agent_updates::mock_agent_row();
            (claude.id, claude.agent, claude.name) = (
                "claude".into(),
                trek_core::AgentId::ClaudeCode.key(),
                "Claude Code".into(),
            );
            ws.agent_updates.found.push(claude);
            ws.agent_updates.runner = Runner::Gated(gate);
        });
        let id = trek.send(cx, "hello");
        trek.wait_done(cx, &id, RunState::Idle).await;
        trek.update(cx, |ws, cx| ws.rename(&id, "placeholder".into(), cx));
        trek.update(cx, |ws, cx| ws.update_agent("claude", cx));
        // Claude Code writes titles: not while its CLI is being replaced.
        trek.update(cx, |ws, cx| ws.regenerate_title(&id, true, cx));
        assert_eq!(
            trek.read(cx, |ws, _| ws.thread(&id).map(|t| t.title.clone()))
                .as_deref(),
            Some("placeholder")
        );
        assert_eq!(
            trek.read(cx, |ws, _| ws.agent_updates.titles.clone()),
            [(id.clone(), true)]
        );
        release.send(()).await.unwrap();
        trek.wait(cx, "Claude Code to update", |ws| {
            matches!(ws.agent_updates.job("claude"), Some(Job::Updated { .. }))
        })
        .await;
        assert!(trek.read(cx, |ws, _| ws.agent_updates.titles.is_empty()));
        assert_ne!(
            trek.read(cx, |ws, _| ws.thread(&id).map(|t| t.title.clone()))
                .as_deref(),
            Some("placeholder"),
            "written once it's back"
        );
    });
}

#[test]
fn an_update_waits_for_its_agents_background_work() {
    run(async |cx| {
        let trek = open(cx);
        let runs = found(&trek, cx);
        // Answered, with a dev server left running: replacing the CLI would end it.
        // Serving through the Queued checks below (a click and two frames): a runner busy with
        // other builds can take well over eight seconds to reach them, so it serves for fifteen.
        let id = trek.send(cx, "mock:server 15s");
        trek.wait_done(cx, &id, RunState::Idle).await;
        assert!(trek.read(cx, |ws, _| !ws.live[&id].background.is_empty()
            && !ws.turn_running(&id)));
        trek.update(cx, |ws, cx| ws.update_agent("mock", cx));
        assert_eq!(job(&trek, cx, "mock"), Some(Job::Queued));
        trek.click(cx, "agent-updates");
        trek.render(cx);
        assert!(trek.visible(cx, "agent-update-waiting-mock"));
        // The server exits between turns: the update goes then, not before.
        let t = id.clone();
        trek.wait(cx, "the mock agent to update", |ws| {
            matches!(ws.agent_updates.job("mock"), Some(Job::Updated { .. }))
        })
        .await;
        assert!(trek.read(cx, |ws, _| ws.live[&t].background.is_empty()));
        assert_eq!(runs.load(Ordering::SeqCst), 1);
        assert!(
            trek.read(cx, |ws, _| ws.live[&id].commands.is_none()),
            "its idle session went before the files changed"
        );
    });
}

#[test]
fn an_update_waiting_on_a_dev_server_doesnt_hold_back_trek_restarting() {
    run(async |cx| {
        let trek = open(cx);
        found(&trek, cx);
        // A dev server with no end, and the agent's update waiting on it.
        let id = trek.send(cx, "mock:server");
        trek.wait_done(cx, &id, RunState::Idle).await;
        trek.update(cx, |ws, cx| ws.update_agent("mock", cx));
        assert_eq!(job(&trek, cx, "mock"), Some(Job::Queued));
        assert!(
            !trek.read(cx, |ws, _| ws.work_in_flight()),
            "it isn't about to start"
        );
        // Trek's own update counts down and goes ahead; the restart ends the server anyway.
        let staged = common::data_dir().join("no-such-update/Trek.app");
        trek.update(cx, |ws, cx| {
            ws.updater.status = UpdateStatus::Ready {
                version: "9.9.9".into(),
                staged,
            };
            ws.restart_to_update(cx);
        });
        cx.executor()
            .advance_clock(trek_app::workspace::RESTART_GRACE);
        cx.run_until_parked();
        let status = trek.read(cx, |ws, _| ws.updater.status.clone());
        assert!(
            matches!(&status, UpdateStatus::Failed(e) if e.contains(common::INSTALL_BLOCKED)),
            "{status:?}"
        );
        assert!(
            trek.read(cx, |ws, _| !ws.live[&id].background.is_empty()),
            "the server was still running"
        );
    });
}

#[test]
fn a_parent_whose_agent_updated_while_its_sub_agent_reported_still_wakes() {
    run(async |cx| {
        let trek = open(cx);
        found(&trek, cx);
        let (release, gate) = async_channel::bounded::<()>(1);
        trek.update(cx, |ws, _| ws.agent_updates.runner = Runner::Gated(gate));
        // Long enough that a loaded runner still finds the job Queued while the sub-agent works:
        // it can't be asked for before the parent's answer, and the sub-agent's clock runs from
        // its start, so a stall of seconds between the two would otherwise let it finish first.
        let id = trek.send(cx, "mock:delegate mock:long 15s");
        let p = id.clone();
        trek.wait(cx, "the parent's answer", move |ws| {
            ws.live[&p].turn_started.is_none() && !ws.children(&p).is_empty()
        })
        .await;
        // Asked for while the sub-agent (the same agent) works: it starts as that turn ends, so
        // the report arrives while the agent's CLI is being replaced and has to wait.
        trek.update(cx, |ws, cx| ws.update_agent("mock", cx));
        assert_eq!(job(&trek, cx, "mock"), Some(Job::Queued));
        trek.wait(cx, "the update to start", |ws| {
            matches!(ws.agent_updates.job("mock"), Some(Job::Running))
        })
        .await;
        let p = id.clone();
        trek.wait(cx, "the report to be held", move |ws| ws.wakes_held(&p))
            .await;
        assert!(
            trek.read(cx, |ws, _| ws.waiting(&id)
                && matches!(ws.agent_updates.job("mock"), Some(Job::Running))),
            "still waiting, its report held"
        );
        assert!(!trek.items(cx, &id).iter().any(|i| matches!(i, trek_core::store::Item::User { text, .. } if trek_core::orchestrate::is_wake(text))));
        // Done: the report goes to a session of the new version.
        release.send(()).await.unwrap();
        let p = id.clone();
        trek.wait(cx, "the wake-up", move |ws| ws.live[&p].items.iter().any(|i| matches!(i, trek_core::store::Item::User { text, .. } if trek_core::orchestrate::is_wake(text)))).await;
        trek.wait_done(cx, &id, RunState::Idle).await;
        assert!(!trek.read(cx, |ws, _| ws.waiting(&id)));
        assert!(
            trek.read(cx, |ws, _| ws.store.held_reports().unwrap())
                .is_empty()
        );
    });
}

/// The card's footer and every row keep their buttons inside the card: in Console's monospace
/// (wider than Inter: the owner's screenshot had "Update all" past the edge), with an agent whose
/// name and versions run long, and in a window too narrow for the card's full width.
#[test]
fn the_cards_buttons_stay_inside_it_in_a_wide_font_and_a_narrow_window() {
    use gpui_kit::{SharedString, px, size};
    run(async |cx| {
        let trek = open(cx);
        found(&trek, cx);
        trek.update(cx, |ws, cx| {
            let mut long = ws.agent_updates.found[1].clone();
            long.id = "long".into();
            long.name = "An agent with a name far longer than the card has room for".into();
            long.installed = Some("2026.11.17-nightly+build.4471.gabcdef0".into());
            long.latest = Some("2026.11.18-nightly+build.4502.g1234567".into());
            ws.agent_updates.found.push(long);
            cx.notify();
        });
        for theme in ["console", "trek"] {
            cx.update(|cx| trek_app::themes::switch_to(theme, &trek.ws, cx));
            for width in [1280., 560., 380.] {
                cx.simulate_window_resize(trek.window, size(px(width), px(820.)));
                trek.render(cx);
                if !trek.visible(cx, "agent-updates-card") {
                    trek.click(cx, "agent-updates");
                    trek.render(cx);
                }
                let card = trek
                    .bounds(cx, "agent-updates-card")
                    .unwrap_or_else(|| panic!("{theme} at {width}: the card is open"));
                assert!(
                    card.size.width <= px(width - 23.),
                    "{theme} at {width}: the card fits the window ({:?})",
                    card.size.width
                );
                let mut inside = |id: String| {
                    let b = trek
                        .bounds(cx, SharedString::from(id.clone()))
                        .unwrap_or_else(|| panic!("{theme} at {width}: {id} is drawn"));
                    assert!(
                        b.left() >= card.left() && b.right() <= card.right() + px(0.5),
                        "{theme} at {width}: {id} ({:?}..{:?}) inside the card ({:?}..{:?})",
                        b.left(),
                        b.right(),
                        card.left(),
                        card.right()
                    );
                    assert!(b.size.width > px(20.), "{id} keeps its size");
                };
                inside("agent-updates-all".into());
                for row in ["codex", "opencode", "pi", "mock", "long"] {
                    inside(format!("agent-update-{row}"));
                    inside(format!("agent-update-row-{row}"));
                }
            }
        }
    });
}

/// An agent installed from the ACP Registry is updated through the same card as the CLIs: once
/// its new version is in (a receipt, as `registry::update` leaves it once the new version has
/// started), settings run that version, and what the old one reported (its models) is asked
/// again. A CLI's update forgets what its old binary reported too.
#[test]
fn a_registry_agents_update_runs_its_new_version_and_its_models_are_asked_again() {
    use trek_core::agent_update::{Builtin, Install, UpdateCommand};
    use trek_core::registry::{AddedAgent, AgentSource};
    run(async |cx| {
        let trek = open(cx);
        let id = format!("fake-reg-{}", std::process::id());
        let key = format!("acp:{id}");
        let home = trek_core::registry::agents_dir().join(&id);
        let at = |v: &str| home.join(v).join("bin").join("agent");
        let agent = |v: &str| AddedAgent {
            id: id.clone(),
            name: "Fake Agent".into(),
            command: at(v).display().to_string(),
            source: AgentSource::Registry,
            version: Some(v.into()),
            distribution: Some("binary".into()),
            ..Default::default()
        };
        // 1.5.0 was installed and seen to start: its receipt is in its folder.
        std::fs::create_dir_all(home.join("1.5.0")).unwrap();
        std::fs::write(
            home.join("1.5.0").join(".trek-install.json"),
            serde_json::to_vec(&agent("1.5.0")).unwrap(),
        )
        .unwrap();
        trek.update(cx, |ws, cx| {
            ws.settings.added_agents.push(agent("1.3.0"));
            ws.sync_added_agents(cx);
            // What each reported before: three models, say.
            ws.acp_info
                .insert(key.clone(), Err("1.3.0's three models".into()));
            ws.acp_info
                .insert("acp:github-copilot".into(), Err("the old Copilot's".into()));
            let registry_row = AgentVersion {
                id: format!("registry:{id}"),
                agent: key.clone(),
                name: "Fake Agent".into(),
                binary: at("1.3.0"),
                installed: Some("1.3.0".into()),
                latest: Some("1.5.0".into()),
                install: Install::Registry {
                    id: id.clone(),
                    distribution: "binary".into(),
                },
                command: Some(UpdateCommand {
                    builtin: Some(Builtin::Registry),
                    ..UpdateCommand::new(at("1.3.0"), &[])
                }),
                error: None,
            };
            let copilot = AgentVersion {
                id: "copilot".into(),
                agent: "acp:github-copilot".into(),
                name: "GitHub Copilot".into(),
                binary: "/opt/homebrew/bin/copilot".into(),
                installed: Some("1.0.113".into()),
                latest: Some("1.0.114".into()),
                install: Install::Native,
                command: Some(UpdateCommand::new("/opt/homebrew/bin/copilot", &["update"])),
                error: None,
            };
            let u = &mut ws.agent_updates;
            u.found = vec![registry_row, copilot];
            u.checked_at = trek_core::store::now_ms();
            u.runner = Runner::Fake(Arc::new(|v: &AgentVersion| Outcome::Updated {
                version: v.latest.clone().unwrap(),
                output: String::new(),
            }));
            cx.notify();
        });
        trek.update(cx, |ws, cx| {
            ws.navigate(Route::Settings(SettingsPage::Agents), cx)
        });
        trek.render(cx);
        let row = format!("agent-update-row-registry:{id}");
        assert!(
            trek.visible(cx, gpui_kit::SharedString::from(row)),
            "listed with the CLIs"
        );
        assert_eq!(
            trek.read(cx, |ws, _| ws.agent_updates.updatable()),
            [format!("registry:{id}"), "copilot".to_string()]
        );

        trek.update(cx, |ws, cx| ws.update_all_agents(cx));
        trek.wait(cx, "both updates", |ws| {
            ws.agent_updates.updatable().is_empty() && !ws.agent_updates.running()
        })
        .await;
        trek.read(cx, |ws, _| {
            let now = ws
                .settings
                .added_agents
                .iter()
                .find(|a| a.id == id)
                .unwrap();
            assert_eq!(now.version.as_deref(), Some("1.5.0"));
            assert_eq!(now.command, at("1.5.0").display().to_string());
            assert_eq!(
                trek_core::catalog::added_agent(&id).and_then(|a| a.version),
                Some("1.5.0".into()),
                "what new sessions start"
            );
            assert!(
                !ws.acp_info.contains_key(&key),
                "its models are asked again"
            );
            assert!(!ws.acp_info.contains_key("acp:github-copilot"));
        });
        let _ = std::fs::remove_dir_all(&home);
    });
}
