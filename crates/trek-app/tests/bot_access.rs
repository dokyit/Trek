//! Each of Trek's bots runs with access of its own, end to end through the workspace and Trek's
//! channel: a bot's thread runs at the bot's level whatever the composer is on, its session has
//! only what it was given (Trek's tools and the owner's connections, each through Trek; never
//! sub-agents), every call to a connection is read by Trek first, and one that sends, submits,
//! deletes, spends or shares waits on the owner's card every time, at every level, never "for the
//! session". A tool Trek can't read is blocked. Bots from before are moved to the safe set and told
//! what changed.

mod common;

use common::{Trek, open_with, run};
use gpui_kit::TestAppContext;
use gpui_kit::test::TestWindowExt as _;
use serde_json::json;
use trek_agents::{Decision, McpTransport};
use trek_app::workspace::bot_access::every_call_reason;
use trek_app::workspace::bots::NewTrekBot;
use trek_app::workspace::permission_requests::EveryTime;
use trek_core::bots::access::Access;
use trek_core::settings::McpServerConfig;
use trek_core::{HandHolding, RunState};

/// Run `work` (a call over Trek's channel, which blocks) on a thread of its own while the
/// workspace carries on.
async fn off_thread<T: Send + 'static>(
    cx: &mut TestAppContext,
    work: impl FnOnce() -> T + Send + 'static,
) -> T {
    let work = std::thread::spawn(work);
    loop {
        cx.run_until_parked();
        if work.is_finished() {
            return work.join().unwrap();
        }
        cx.background_executor
            .timer(std::time::Duration::from_millis(5))
            .await;
    }
}

/// The card waiting on `id`: its request and title, once it's up.
async fn card(trek: &Trek, cx: &mut TestAppContext, id: &str) -> (String, String) {
    trek.wait(cx, "the approval card", |ws| {
        ws.live.get(id).is_some_and(|l| !l.permissions.is_empty())
    })
    .await;
    trek.read(cx, |ws, _| {
        let p = &ws.live[id].permissions[0];
        (p.request_id.clone(), p.title.to_string())
    })
}

/// Trek with the Browser on, two connections of the owner's (one remote, one a command), and
/// the composer at Full access.
fn trek_with_connections(cx: &mut TestAppContext) -> Trek {
    let trek = open_with(cx, |s| {
        s.tools.browser = true;
        s.permissions.full_access_unlocked = true;
        s.general.hand_holding = HandHolding::FullAccess;
        s.tools.mcp_servers = vec![
            McpServerConfig::http("wiki", "http://127.0.0.1:9/mcp", vec![]),
            McpServerConfig::stdio("notes-cli", "notes-mcp", vec!["--stdio".into()]),
        ];
    });
    trek.update(cx, |ws, cx| {
        ws.set_hand_holding(None, HandHolding::FullAccess, cx)
            .unwrap()
    });
    trek
}

/// A Trek bot on the mock agent, and the thread of its first message.
async fn bot_thread(trek: &Trek, cx: &mut TestAppContext) -> (String, String) {
    let bot = trek.update(cx, |ws, cx| {
        ws.bot_add_trek(
            NewTrekBot {
                name: "Quill".into(),
                agent: Some(common::mock()),
                ..Default::default()
            },
            cx,
        )
        .expect("a bot")
    });
    trek.update(cx, |ws, cx| {
        ws.bot_send(&bot, None, "mock:say hello".into(), vec![], cx)
    });
    let b = bot.clone();
    trek.wait(cx, "its thread", move |ws| {
        ws.bot(&b)
            .and_then(|b| b.trek.as_ref())
            .is_some_and(|t| !t.threads.is_empty())
    })
    .await;
    let thread = trek.read(cx, |ws, _| {
        ws.bot(&bot).unwrap().trek.as_ref().unwrap().threads[0].clone()
    });
    trek.wait_done(cx, &thread, RunState::Idle).await;
    (bot, thread)
}

/// An agent a bot's thread can't move to is refused as it's picked: nothing waits for the next
/// message, and new threads don't start on it.
#[test]
fn an_agent_a_bots_thread_refuses_is_no_pick() {
    run(async |cx| {
        let trek = trek_with_connections(cx);
        let (_, thread) = bot_thread(&trek, cx).await;
        let scope = trek_app::workspace::Scope::Thread(thread.clone());
        let failures = common::toasts(&trek, cx);
        trek.update(cx, |ws, cx| {
            ws.settings.general.last_selected = true;
            let before = ws.settings.general.clone();
            let was = ws.chosen_prefs_in(&scope);
            let prefs = trek_app::workspace::Prefs {
                agent: trek_core::AgentId::from_key("acp:cursor"),
                model: None,
                ..was.clone()
            };
            ws.pick_prefs_in(&scope, prefs, cx);
            assert!(ws.pending_switch(&thread).is_none());
            assert_eq!(ws.chosen_prefs_in(&scope), was);
            assert_eq!(ws.settings.general, before);
        });
        cx.run_until_parked();
        let said = failures.borrow().clone();
        assert!(
            said.iter().any(|(m, _)| m.contains("Bots can't run on")),
            "{said:?}"
        );

        // Asked for by a phone, the phone hears no, and nothing else it asked for is done.
        let cursor = trek_core::AgentId::from_key("acp:cursor");
        trek.update(cx, |ws, _| {
            ws.agents.push(trek_core::detect::DetectedAgent {
                agent: cursor.clone(),
                name: "Grok Build".into(),
                path: None,
                version: None,
                availability: trek_core::detect::Availability::Ready,
                models: vec![],
                install_hint: None,
            });
            ws.acp_info.insert(cursor.key(), Ok(Default::default()));
            assert!(ws.ready_agents().contains(&cursor));
        });
        for hold in [true, false] {
            let (reply, mut answer) = tokio::sync::oneshot::channel();
            let req = trek_remote::PrefsRequest {
                thread_id: thread.clone(),
                agent: Some("acp:cursor".into()),
                plan: Some(true),
                hold,
                ..Default::default()
            };
            trek.update(cx, |ws, cx| {
                ws.remote_request(trek_remote::HostRequest::SetPrefs { req, reply }, cx)
            });
            cx.run_until_parked();
            let refused = answer.try_recv().expect("an answer").unwrap_err();
            assert!(refused.message.contains("Bots can't run on"), "{refused:?}");
            trek.read(cx, |ws, _| assert!(!ws.chosen_prefs_in(&scope).plan));
        }
    });
}

#[test]
fn a_bots_thread_runs_at_its_own_level_with_only_what_it_was_given() {
    run(async |cx| {
        let trek = trek_with_connections(cx);
        let (bot, thread) = bot_thread(&trek, cx).await;

        // Its level is its own, not the composer's Full access, and only its settings change it.
        let level = trek.read(cx, |ws, _| ws.thread(&thread).unwrap().hand_holding);
        assert_eq!(level, HandHolding::Supervised);
        let refused = trek
            .update(cx, |ws, cx| {
                ws.set_hand_holding(Some(&thread), HandHolding::FullAccess, cx)
            })
            .unwrap_err();
        assert!(refused.contains("Quill's thread"), "{refused}");

        // Given nothing, its session has its transcript tools alone: no Browser, no connection,
        // no sub-agents.
        let mock = common::mock();
        let (servers, _) = trek.update(cx, |ws, _| ws.session_mcp(&mock, Some(&thread)));
        let names: Vec<&str> = servers.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, [trek_core::orchestrate::SERVER], "{names:?}");
        let McpTransport::Stdio { env, .. } = &servers[0].transport else {
            panic!("{servers:?}");
        };
        assert!(
            env.iter()
                .any(|(k, v)| k == trek_ipc::ENV_TOOLS && v == trek_ipc::TRANSCRIPT_ONLY),
            "no sub-agents: {env:?}"
        );

        // Nor is it told of a board those tools would have; a thread of the user's is.
        let notes = |cx: &TestAppContext, id: &str| {
            trek.read(cx, |ws, _| {
                ws.session_notes(&mock, Some(id), None, std::path::Path::new("/"), false)
                    .unwrap()
            })
        };
        trek.update(cx, |ws, _| ws.settings.tools.team_board = true);
        let board = trek_core::team::AGENT_NOTE;
        assert!(!notes(cx, &thread).contains(board));
        let own = trek.quiet_thread(cx);
        assert!(notes(cx, &own).contains(board));

        // Given the Browser and both connections: each connection through Trek.
        let mut access = Access::safe();
        for c in ["trek-browser", "wiki", "notes-cli"] {
            access.set(c, true);
        }
        access.level = HandHolding::Auto;
        trek.update(cx, |ws, cx| ws.bot_set_access(&bot, access, cx));
        assert_eq!(
            trek.read(cx, |ws, _| ws.thread(&thread).unwrap().hand_holding),
            HandHolding::Auto,
            "its open threads move to its new level"
        );
        let (servers, key) = trek.update(cx, |ws, _| ws.session_mcp(&mock, Some(&thread)));
        let key = key.expect("a channel");
        let by = |name: &str| servers.iter().find(|s| s.name == name).cloned();
        assert!(by("trek-browser").is_some());
        let McpTransport::Stdio { args, .. } = by("wiki").unwrap().transport else {
            panic!()
        };
        assert_eq!(args, ["remote", "wiki"]);
        let McpTransport::Stdio { args, env, .. } = by("notes-cli").unwrap().transport else {
            panic!()
        };
        assert_eq!(
            args,
            [
                "filter",
                "--guard",
                "notes-cli",
                "--",
                "notes-mcp",
                "--stdio"
            ]
        );
        assert!(
            env.iter().any(|(k, _)| k.starts_with("TREK_IPC")),
            "{env:?}"
        );

        // A call that sends waits on the card, which shows all it would send.
        let client = trek.read(cx, |ws, _| ws.ipc.as_ref().unwrap().client(&key));
        let guard = |name: &str, arguments: serde_json::Value| {
            let client = client.clone();
            let params = json!({ "server": "notes-cli", "name": name, "arguments": arguments });
            move || client.call(trek_ipc::remote::GUARD, &params)
        };
        let waiting = std::thread::spawn(guard(
            "send_message",
            json!({ "to": "sam@example.com", "body": "Running 10 min late" }),
        ));
        let (request, title) = card(&trek, cx, &thread).await;
        assert_eq!(title, "Quill wants to send something another person gets");
        let detail = trek.read(cx, |ws, _| ws.live[&thread].permissions[0].detail.clone());
        assert!(
            detail.contains("sam@example.com") && detail.contains("Running 10 min late"),
            "{detail}"
        );
        assert_eq!(trek.run_state(cx, &thread), RunState::NeedsYou);
        // Never for the session, and no level answers it.
        assert!(!trek.read(cx, |ws, _| ws.session_approval_offered(&thread, &request)));
        assert_eq!(
            trek.read(cx, |ws, _| ws.rule_asking(&thread, &request)),
            Some(EveryTime::Trek(every_call_reason()))
        );
        trek.update(cx, |ws, cx| {
            ws.respond(&thread, &request, Decision::Deny, cx)
        });
        let declined = off_thread(cx, move || waiting.join().unwrap())
            .await
            .unwrap_err();
        assert!(declined.contains("didn't allow"), "{declined}");

        // Allowed, it goes on; a read goes on without asking.
        let waiting = std::thread::spawn(guard("delete_note", json!({ "id": "n1" })));
        let (request, title) = card(&trek, cx, &thread).await;
        assert_eq!(title, "Quill wants to delete something");
        trek.update(cx, |ws, cx| {
            ws.respond(&thread, &request, Decision::Allow, cx)
        });
        off_thread(cx, move || waiting.join().unwrap())
            .await
            .expect("allowed");
        off_thread(cx, guard("search_notes", json!({ "q": "dentist" })))
            .await
            .expect("a read");
        assert!(trek.read(cx, |ws, _| ws.live[&thread].permissions.is_empty()));

        // A tool Trek can't read is blocked, said in the bot's Activity.
        let blocked = off_thread(cx, guard("frobnicate", json!({})))
            .await
            .unwrap_err();
        assert!(
            blocked.contains("can't tell what frobnicate does"),
            "{blocked}"
        );
        let activity = trek.read(cx, |ws, _| ws.bots.log(&bot).unwrap().activity.clone());
        assert!(
            activity
                .iter()
                .any(|e| e.text.contains("Blocked frobnicate")),
            "{activity:?}"
        );

        // Taken away, a connection is refused at Trek whatever reaches the channel.
        let mut access = trek.read(cx, |ws, _| {
            ws.bot(&bot)
                .unwrap()
                .trek
                .as_ref()
                .unwrap()
                .access
                .clone()
                .unwrap()
        });
        access.set("wiki", false);
        access.set("trek-browser", false);
        trek.update(cx, |ws, cx| ws.bot_set_access(&bot, access, cx));
        let wiki = off_thread(cx, {
            let client = client.clone();
            move || {
                client.call(
                    trek_ipc::remote::CALL,
                    &json!({ "server": "wiki", "name": "search_threads", "arguments": {} }),
                )
            }
        })
        .await
        .unwrap_err();
        assert!(wiki.contains("wasn't given wiki"), "{wiki}");
        let browser = off_thread(cx, {
            let client = client.clone();
            move || client.call("browser_open", &json!({ "url": "https://example.com" }))
        })
        .await
        .unwrap_err();
        assert!(browser.contains("wasn't given Browser"), "{browser}");
        // Nor can it start a sub-agent.
        let sub = off_thread(cx, {
            let client = client.clone();
            move || client.call("delegate_task", &json!({ "prompt": "send the email" }))
        })
        .await
        .unwrap_err();
        assert!(sub.contains("can't start sub-agents"), "{sub}");
    });
}

#[test]
fn a_bot_from_before_gets_the_safe_set_and_is_told_what_changed() {
    run(async |cx| {
        // A bot saved before bots had access of their own: no `access` in its record.
        let data = trek_core::paths::data_dir();
        let bots = data.join("bots");
        std::fs::create_dir_all(&bots).unwrap();
        std::fs::write(
            bots.join("bots.json"),
            json!({ "bots": [{
                "id": "old1", "platform": "trek", "name": "Wren", "created": 1,
                "trek": { "role": "Errands", "threads": [] },
            }] })
            .to_string(),
        )
        .unwrap();
        let trek = trek_with_connections(cx);
        trek.update(cx, |ws, cx| ws.bots_ensure(cx));
        let (access, activity) = trek.read(cx, |ws, _| {
            (
                ws.bot("old1")
                    .and_then(|b| b.trek.as_ref())
                    .and_then(|t| t.access.clone()),
                ws.bots.log("old1").unwrap().activity.clone(),
            )
        });
        let access = access.expect("moved to the safe set");
        assert_eq!(access.level(), HandHolding::Supervised);
        assert!(access.connections.is_empty());
        let before = access.before.clone().expect("what it had is kept");
        assert_eq!(before.level, HandHolding::FullAccess);
        assert!(before.connections.contains(&"trek-browser".to_string()));
        assert!(before.connections.contains(&"wiki".to_string()));
        let note = &activity.last().unwrap().text;
        assert!(
            note.contains("Full access") && note.contains("wiki") && note.contains("claude.ai"),
            "{note}"
        );
        // Once: loading again changes nothing.
        let saved = trek_core::bots::store::load();
        assert_eq!(saved[0].trek.as_ref().unwrap().access, Some(access));
    });
}

#[test]
fn several_accounts_of_one_kind_are_given_one_by_one_or_all_at_once() {
    run(async |cx| {
        // Two Gmail accounts, each its own sign-in at Gmail's address.
        const GMAIL: &str = "https://gmailmcp.googleapis.com/mcp/v1";
        let trek = open_with(cx, |s| {
            let signed_in = |name: &str| McpServerConfig {
                signed_in: true,
                ..McpServerConfig::http(name, GMAIL, vec![])
            };
            s.tools.mcp_servers = vec![
                signed_in("gmail"),
                signed_in("gmail-work"),
                // Nobody signed in to this one yet, so no bot gets it either.
                McpServerConfig::http("gmail-new", GMAIL, vec![]),
            ];
        });
        let (bot, thread) = bot_thread(&trek, cx).await;
        let mock = common::mock();
        let given = |trek: &Trek, cx: &mut TestAppContext| {
            let (servers, _) = trek.update(cx, |ws, _| ws.session_mcp(&mock, Some(&thread)));
            servers
                .iter()
                .filter(|s| s.name.starts_with("gmail"))
                .map(|s| {
                    let McpTransport::Stdio { args, .. } = &s.transport else {
                        panic!("{s:?}")
                    };
                    assert_eq!(args, &["remote", s.name.as_str()], "through Trek");
                    s.name.clone()
                })
                .collect::<Vec<_>>()
        };

        // One account given: only that one.
        let mut access = Access::safe();
        access.set("gmail", true);
        trek.update(cx, |ws, cx| ws.bot_set_access(&bot, access.clone(), cx));
        assert_eq!(given(&trek, cx), ["gmail"]);
        let key = trek
            .update(cx, |ws, _| ws.session_mcp(&mock, Some(&thread)))
            .1
            .expect("a channel");
        let client = trek.read(cx, |ws, _| ws.ipc.as_ref().unwrap().client(&key));
        let send = move |server: &'static str| {
            let client = client.clone();
            move || {
                client.call(
                    trek_ipc::remote::CALL,
                    &json!({ "server": server, "name": "send_message",
                             "arguments": { "to": "sam@example.com", "body": "Hi" } }),
                )
            }
        };
        let other = off_thread(cx, send("gmail-work")).await.unwrap_err();
        assert!(other.contains("wasn't given gmail-work"), "{other}");

        // Every Gmail account, now and any added later.
        access.set("gmail", false);
        access.set_kind("gmail", true);
        trek.update(cx, |ws, cx| ws.bot_set_access(&bot, access, cx));
        assert_eq!(given(&trek, cx), ["gmail", "gmail-work"]);

        // Neither sends, and there's no card to say yes to (docs/career.md).
        let refused = off_thread(cx, send("gmail-work")).await.unwrap_err();
        assert!(refused.contains("write drafts, nothing more"), "{refused}");
        assert!(trek.read(cx, |ws, _| ws.live[&thread].permissions.is_empty()));
    });
}

/// No bot runs on an agent that also loads the servers in its own config (OpenCode, Droid, any
/// ACP agent): their calls would never reach Trek's card. Claude Code, Codex and Trek's own loop
/// are held to what the bot was given.
#[test]
fn no_bot_runs_on_an_agent_that_brings_its_own_connections() {
    use trek_app::workspace::Workspace;
    use trek_core::AgentId;
    run(async |cx| {
        let trek = trek_with_connections(cx);
        for agent in [
            AgentId::OpenCode,
            AgentId::Droid,
            AgentId::Acp("goose".into()),
        ] {
            let why = trek
                .update(cx, |ws, cx| {
                    ws.bot_add_trek(
                        NewTrekBot {
                            name: "Quill".into(),
                            agent: Some(agent.clone()),
                            ..Default::default()
                        },
                        cx,
                    )
                })
                .unwrap_err()
                .to_string();
            assert!(why.contains("own settings"), "{agent:?}: {why}");
        }
        for agent in [AgentId::ClaudeCode, AgentId::Codex, common::mock()] {
            assert!(Workspace::keeps_to_given_servers(&agent), "{agent:?}");
        }
        let offered = trek.read(cx, |ws, _| ws.bot_agents());
        assert!(
            offered.iter().all(Workspace::keeps_to_given_servers),
            "{offered:?}"
        );
    });
}

/// A connection removed takes the bots' grants of it along: the next account added under its
/// name (`gmail-2` again) isn't given to a bot that had the old one.
#[test]
fn a_removed_connections_name_doesnt_carry_its_grants_to_the_next_account() {
    use trek_core::bots::access::Conn;
    run(async |cx| {
        let trek = trek_with_connections(cx);
        let bot = trek.update(cx, |ws, cx| {
            ws.bot_add_trek(
                NewTrekBot {
                    name: "Quill".into(),
                    agent: Some(common::mock()),
                    ..Default::default()
                },
                cx,
            )
            .expect("a bot")
        });
        let mut access = Access::safe();
        access.set("wiki", true);
        access.set("notes-cli", true);
        trek.update(cx, |ws, cx| ws.bot_set_access(&bot, access, cx));
        trek.update(cx, |ws, cx| ws.remove_mcp_server("wiki", cx));
        trek.update(cx, |ws, _| {
            ws.settings.tools.mcp_servers.push(McpServerConfig::http(
                "wiki",
                "http://127.0.0.1:9/another",
                vec![],
            ))
        });
        let a = trek.read(cx, |ws, _| {
            ws.bot(&bot)
                .and_then(|b| b.trek.as_ref())
                .and_then(|t| t.access.clone())
                .unwrap()
        });
        assert!(!a.has(Conn::named("wiki")), "{a:?}");
        assert!(a.has(Conn::named("notes-cli")), "the other stays");
    });
}

/// A bot's level is picked in its settings. One that is held to asking keeps the others in sight,
/// and a click on them changes nothing.
#[test]
fn a_held_bots_other_levels_take_no_click() {
    use trek_core::bots::access::Grant;
    run(async |cx| {
        let trek = open_with(cx, |_| {});
        let (bot, _) = bot_thread(&trek, cx).await;
        trek.update(cx, |ws, cx| {
            ws.open_bots(cx);
            ws.select_bot(Some(bot.clone()), cx);
        });
        // Tall enough that Access is on screen without scrolling.
        cx.simulate_window_resize(trek.window, gpui_kit::size(1280f32.into(), 2400f32.into()));
        trek.render(cx);
        trek.click(cx, "bot-header");
        trek.render(cx);
        let kept = |cx: &mut TestAppContext| {
            trek.read(cx, |ws, _| {
                let t = ws.bot(&bot).unwrap().trek.as_ref().unwrap();
                t.access.clone().unwrap_or_default()
            })
        };
        trek.click(cx, ("bot-level", 2usize));
        assert_eq!(kept(cx).level, HandHolding::Auto);

        let mut access = kept(cx);
        access.connections = vec![Grant::Connection(trek_core::desk::CV.into())];
        trek.update(cx, |ws, cx| {
            assert!(ws.bot_held(&access));
            ws.bot_set_access(&bot, access, cx);
        });
        trek.render(cx);
        for level in 0..3usize {
            assert!(trek.visible(cx, ("bot-level", level)), "{level}");
        }
        // A screen reader hears which can't be chosen; the level it runs at is no such thing.
        let off = trek.window(cx, |window, _| {
            [0usize, 1, 2].map(|i| window.find(("bot-level", i)).disabled() == Some(true))
        });
        assert_eq!(off, [false, true, true]);
        trek.click(cx, ("bot-level", 1usize));
        assert_eq!(kept(cx).level, HandHolding::Auto, "its own level is kept");
    });
}
