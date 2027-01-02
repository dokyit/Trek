//! Google's agents on a personal plan run only in threads the user drives (`trek_core::google`,
//! docs/google-agents.md): no other agent, consult, schedule or plugin drives them, and they run
//! none of Trek's sub-agents. On an API key, the same paths work. Antigravity is always on a
//! personal plan; Gemini CLI is on an API key here, by its settings. No test starts either agent:
//! each call that gets past the check stops at the next one (a model it hasn't, a missing prompt).

mod common;

use common::{Trek, data_dir, open, run};
use gpui_kit::TestAppContext;
use serde_json::{Value, json};
use trek_agents::AcpInfo;
use trek_core::catalog::ModelInfo;
use trek_core::detect::{Availability, DetectedAgent};
use trek_core::limit::{LimitScope, Pause};
use trek_core::{AgentId, Effort, HandHolding};

const REFUSED: &str = "is on a personal Google plan";

fn antigravity() -> AgentId {
    AgentId::Acp("antigravity".into())
}

fn gemini() -> AgentId {
    AgentId::Acp("gemini".into())
}

fn refused(r: Result<impl std::fmt::Debug, impl std::fmt::Debug + Into<String>>) -> String {
    let err: String = r.expect_err("refused").into();
    assert!(err.contains(REFUSED), "{err}");
    assert!(err.contains(trek_core::google::DOC_URL), "{err}");
    assert!(err.contains("API key"), "{err}");
    err
}

/// Antigravity and Gemini CLI found and signed in, each with one model; Gemini CLI's settings
/// say it signs in with an API key.
fn google_agents(trek: &Trek, cx: &mut TestAppContext) {
    // Once: written again, it's empty for a moment, as another test may be reading it.
    static SETTINGS: std::sync::Once = std::sync::Once::new();
    SETTINGS.call_once(|| {
        let dir = data_dir().join("gemini-settings");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("settings.json"),
            r#"{"security":{"auth":{"selectedType":"gemini-api-key"}}}"#,
        )
        .unwrap();
        trek_core::google::use_gemini_settings_dir(dir);
    });
    trek.update(cx, |ws, _| {
        for (agent, name) in [(antigravity(), "Antigravity CLI"), (gemini(), "Gemini CLI")] {
            ws.agents.push(DetectedAgent {
                agent: agent.clone(),
                name: name.into(),
                path: None,
                version: None,
                availability: Availability::Ready,
                models: vec![],
                install_hint: None,
            });
            ws.acp_info.insert(
                agent.key(),
                Ok(AcpInfo {
                    models: vec![ModelInfo {
                        id: "model-1".into(),
                        name: "Model 1".into(),
                        efforts: vec![],
                        tier: 0,
                        fast: None,
                        context: None,
                        caps: None,
                        about: None,
                        older: false,
                    }],
                    ..Default::default()
                }),
            );
        }
    });
}

/// A thread of `agent` in the project, nothing sent; `started_by`: the thread whose agent
/// started it.
fn thread_on(
    trek: &Trek,
    cx: &mut TestAppContext,
    agent: AgentId,
    started_by: Option<&str>,
) -> String {
    let by = started_by.map(String::from);
    trek.update(cx, |ws, cx| {
        let mut t = ws
            .store
            .create_thread(
                Some(&trek.project),
                agent,
                None,
                Effort::Medium,
                HandHolding::Auto,
            )
            .expect("thread");
        t.started_by = by;
        ws.store.save_thread(&t).expect("save");
        ws.reload(cx);
        t.id
    })
}

#[test]
fn delegate_task_refuses_a_personal_plan_google_agent_and_takes_an_api_key_one() {
    run(async |cx| {
        let trek = open(cx);
        google_agents(&trek, cx);
        let id = trek.quiet_thread(cx);
        let ask = |trek: &Trek, cx: &mut TestAppContext, params: Value| {
            trek.update(cx, |ws, cx| ws.delegate(&id, &params, cx))
        };
        for name in ["antigravity", "acp:antigravity", "Antigravity CLI"] {
            let err = refused(ask(
                &trek,
                cx,
                json!({ "title": "Review", "prompt": "Review it", "agent": name }),
            ));
            assert!(err.contains("sub-agent"), "{err}");
        }
        // On an API key it goes on to the model it was asked for.
        let err = ask(
            &trek,
            cx,
            json!({ "title": "Review", "prompt": "Review it", "agent": "acp:gemini", "model": "nope" }),
        )
        .unwrap_err();
        assert!(err.contains("has no model “nope”"), "{err}");
        assert!(trek.read(cx, |ws, _| ws.children(&id).is_empty()));
    });
}

#[test]
fn a_personal_plan_google_thread_runs_no_sub_agents_or_consults() {
    run(async |cx| {
        let trek = open(cx);
        google_agents(&trek, cx);
        let own = thread_on(&trek, cx, antigravity(), None);
        let params = json!({ "title": "Review", "prompt": "mock:long 1s", "agent": "direct:mock" });
        refused(trek.update(cx, |ws, cx| ws.delegate(&own, &params, cx)));
        refused(trek.update(cx, |ws, cx| {
            ws.start_agent_thread(
                &own,
                &json!({ "prompt": "mock:long 1s", "agent": "direct:mock" }),
                cx,
            )
        }));
        let why = trek.read(cx, |ws, _| ws.consult_unavailable(&antigravity()));
        assert!(why.is_some_and(|w| w.contains(REFUSED)));
        // On an API key it may: the call goes on to the model.
        let keyed = thread_on(&trek, cx, gemini(), None);
        let params =
            json!({ "title": "Review", "prompt": "x", "agent": "direct:mock", "model": "nope" });
        let err = trek
            .update(cx, |ws, cx| ws.delegate(&keyed, &params, cx))
            .unwrap_err();
        assert!(err.contains("has no model"), "{err}");
        let why = trek.read(cx, |ws, _| ws.consult_unavailable(&gemini()));
        assert!(why.as_ref().is_none_or(|w| !w.contains(REFUSED)), "{why:?}");
    });
}

#[test]
fn start_thread_and_handoff_refuse_a_personal_plan_google_agent() {
    run(async |cx| {
        let trek = open(cx);
        google_agents(&trek, cx);
        let id = trek.quiet_thread(cx);
        refused(trek.update(cx, |ws, cx| {
            ws.start_agent_thread(
                &id,
                &json!({ "prompt": "Fix it", "agent": "antigravity" }),
                cx,
            )
        }));
        let err = trek
            .update(cx, |ws, cx| {
                ws.start_agent_thread(
                    &id,
                    &json!({ "prompt": "Fix it", "agent": "acp:gemini", "model": "nope" }),
                    cx,
                )
            })
            .unwrap_err();
        assert!(err.contains("has no model"), "{err}");
        refused(trek.update(cx, |ws, cx| {
            ws.handoff(
                &id,
                &json!({ "brief": "Carry on", "agent": "antigravity" }),
                cx,
            )
        }));
        let err = trek
            .update(cx, |ws, cx| {
                ws.handoff(
                    &id,
                    &json!({ "brief": "Carry on", "agent": "acp:gemini", "model": "nope" }),
                    cx,
                )
            })
            .unwrap_err();
        assert!(err.contains("has no model"), "{err}");
    });
}

#[test]
fn send_to_thread_refuses_a_personal_plan_google_thread() {
    run(async |cx| {
        let trek = open(cx);
        google_agents(&trek, cx);
        let id = trek.quiet_thread(cx);
        let personal = thread_on(&trek, cx, antigravity(), Some(&id));
        refused(trek.update(cx, |ws, cx| {
            ws.send_to_thread(&id, &personal, Some("Next step"), None, cx)
        }));
        // On an API key it goes on to what the call lacks.
        let keyed = thread_on(&trek, cx, gemini(), Some(&id));
        let err = trek
            .update(cx, |ws, cx| ws.send_to_thread(&id, &keyed, None, None, cx))
            .unwrap_err();
        assert!(err.contains("needs a prompt"), "{err}");
    });
}

#[test]
fn consults_and_agents_lists_leave_out_personal_plan_google_agents() {
    run(async |cx| {
        let trek = open(cx);
        google_agents(&trek, cx);
        let id = trek.quiet_thread(cx);
        let why = trek_app::composer::consult_refusal(&antigravity());
        refused(why.map_or(Ok(()), Err));
        assert_eq!(trek_app::composer::consult_refusal(&gemini()), None);
        let (agents, arena) = trek.read(cx, |ws, _| {
            (
                trek_app::composer::consult_agents(ws),
                trek_app::composer::arena_options(ws),
            )
        });
        assert!(!agents.contains(&antigravity()) && agents.contains(&gemini()));
        assert!(arena.iter().all(|(a, _)| *a != antigravity()));
        assert!(arena.iter().any(|(a, _)| *a == gemini()));
        // What list_models tells an agent: not on offer, and why.
        let listed = trek
            .read(cx, |ws, _| ws.list_models(&id, &serde_json::json!({})))
            .unwrap();
        let keys: Vec<&str> = listed["agents"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|a| a["agent"].as_str())
            .collect();
        assert!(
            !keys.contains(&"acp:antigravity") && keys.contains(&"acp:gemini"),
            "{keys:?}"
        );
        let held = &listed["not_offered"][0];
        assert_eq!(held["agent"], "acp:antigravity");
        assert!(held["why"].as_str().unwrap().contains(REFUSED));
    });
}

#[test]
fn no_schedule_resumes_a_personal_plan_google_thread_at_a_limit_reset() {
    run(async |cx| {
        let trek = open(cx);
        google_agents(&trek, cx);
        let pause = |trek: &Trek, cx: &mut TestAppContext, id: &str| {
            let id = id.to_string();
            trek.update(cx, |ws, cx| {
                let now = ws.now();
                let p = Pause::new(
                    "Limit reached".into(),
                    Some(now + 3_600_000),
                    LimitScope::Other,
                    now,
                    false,
                );
                let mut t = ws.store.thread(&id).unwrap().expect("thread");
                t.paused = Some(p);
                ws.store.save_thread(&t).unwrap();
                ws.reload(cx);
                ws.resume_at_reset(&id, cx);
                (
                    ws.held_from_schedules(&id),
                    ws.pause(&id).is_some_and(|p| p.resume),
                )
            })
        };
        let personal = thread_on(&trek, cx, antigravity(), None);
        assert_eq!(pause(&trek, cx, &personal), (true, false), "no resume set");
        let keyed = thread_on(&trek, cx, gemini(), None);
        assert_eq!(
            pause(&trek, cx, &keyed),
            (false, true),
            "resumes at the reset"
        );
    });
}

#[test]
fn a_plugin_cant_send_to_a_personal_plan_google_thread() {
    run(async |cx| {
        let trek = open(cx);
        google_agents(&trek, cx);
        let personal = thread_on(&trek, cx, antigravity(), None);
        let ws = trek.ws.clone();
        refused(cx.update(|cx| {
            trek_app::plugins::send_to_thread("a-plugin", &personal, "Hello", &ws, cx)
        }));
    });
}

#[test]
fn google_agents_carry_the_note_and_have_no_second_accounts() {
    for agent in [
        antigravity(),
        gemini(),
        AgentId::Acp("antigravity-acp".into()),
    ] {
        assert!(trek_core::google::kind(&agent).is_some(), "{agent:?}");
        // No rotating through Google accounts: only Claude Code and Codex have accounts.
        assert!(!trek_core::accounts::supported(&agent), "{agent:?}");
    }
    assert!(trek_core::google::NOTE.starts_with("Personal Google plans:"));
}

#[test]
fn no_trek_bot_runs_on_a_personal_plan_google_agent() {
    use trek_app::workspace::bots::NewTrekBot;
    run(async |cx| {
        let trek = open(cx);
        google_agents(&trek, cx);
        let add = |trek: &Trek, cx: &mut TestAppContext, agent: Option<AgentId>| {
            trek.update(cx, |ws, cx| {
                ws.bot_add_trek(
                    NewTrekBot {
                        name: "Helper".into(),
                        agent,
                        ..Default::default()
                    },
                    cx,
                )
                .map_err(|e| e.to_string())
            })
        };
        refused(add(&trek, cx, Some(antigravity())));
        // On an API key Google's rule allows it, but no bot runs on an ACP agent: it also
        // loads its own config's servers, past the bot's (tests/bot_access.rs).
        let why = add(&trek, cx, Some(gemini())).expect_err("no bot on an ACP agent");
        assert!(
            !why.contains(REFUSED) && why.contains("own settings"),
            "{why}"
        );
        let offered = trek.read(cx, |ws, _| ws.bot_agents());
        assert!(!offered.contains(&antigravity()) && !offered.contains(&gemini()));
        // A bot with no agent of its own falls back to the default one: not when that's a Google
        // agent on a personal plan. Its conversation doesn't start, and the bot says why.
        let bot = add(&trek, cx, None).expect("a bot on the default agent");
        let before = trek.read(cx, |ws, _| ws.threads.len());
        trek.update(cx, |ws, cx| {
            ws.draft_prefs.agent = antigravity();
            ws.bot_send(&bot, None, "Hello".into(), vec![], cx);
        });
        let (after, error) = trek.read(cx, |ws, _| {
            (ws.threads.len(), ws.bots.errors.get(&bot).cloned())
        });
        assert_eq!(after, before, "no thread started");
        refused(error.map_or(Ok(()), Err));
        // The bot's composer can't move it onto one either.
        refused(trek.update(cx, |ws, cx| {
            ws.bot_set_prefs(&bot, Some(antigravity()), None, None, cx)
        }));
        // Its schedule comes due: refused once, and not again every tick until the next run.
        let failures = |trek: &Trek, cx: &TestAppContext| {
            trek.read(cx, |ws, _| {
                ws.bots
                    .log(&bot)
                    .map_or(0, |l| l.activity.iter().filter(|a| a.failed).count())
            })
        };
        trek.update(cx, |ws, _| {
            let b = ws.bots.bots.iter_mut().find(|b| b.id == bot).unwrap();
            b.created = 0;
            let t = b.trek.as_mut().unwrap();
            t.schedule = Some(trek_core::bots::Schedule::Day { hour: 0, minute: 0 });
            t.routine = "Check the inbox".into();
        });
        let before = failures(&trek, cx);
        trek.update(cx, |ws, cx| ws.bots_tick(cx));
        assert_eq!(failures(&trek, cx), before + 1);
        trek.update(cx, |ws, cx| ws.bots_tick(cx));
        assert_eq!(failures(&trek, cx), before + 1, "said once, not each tick");
        assert_eq!(
            trek.read(cx, |ws, _| ws.threads.len()),
            after,
            "still no thread"
        );
    });
}

/// Antigravity CLI and the registry's Google Antigravity both installed: one row, the CLI's,
/// in Settings and in the model menu; the registry one shows when the CLI isn't there. The
/// note under the row stays left of its switch.
#[test]
fn one_antigravity_row_and_its_note_stays_in_the_row() {
    use trek_app::workspace::{Route, SettingsPage};
    run(async |cx| {
        let trek = open(cx);
        google_agents(&trek, cx);
        let registry = AgentId::Acp("antigravity-acp".into());
        trek.update(cx, |ws, cx| {
            ws.agents.push(DetectedAgent {
                agent: registry.clone(),
                name: "Google Antigravity".into(),
                path: None,
                version: None,
                availability: Availability::Ready,
                models: vec![],
                install_hint: None,
            });
            ws.acp_info.insert(registry.key(), Ok(AcpInfo::default()));
            ws.navigate(Route::Settings(SettingsPage::Agents), cx);
        });
        trek.render(cx);
        let cli = antigravity().key();
        assert!(trek.visible(cx, format!("account-{cli}")));
        assert!(!trek.visible(cx, format!("account-{}", registry.key())));
        assert!(trek.read(cx, |ws, _| ws.shadowed_by_cli(&registry)
            && !ws.picker_agents().contains(&registry)
            && ws.picker_agents().contains(&antigravity())));
        let note = trek
            .bounds(cx, format!("google-note-{cli}"))
            .expect("the note");
        let switch = trek
            .bounds(cx, format!("enable-{cli}"))
            .expect("the switch");
        assert!(
            note.right() <= switch.left(),
            "{note:?} runs into {switch:?}"
        );
        // Without the CLI, the registry's Antigravity is the row.
        trek.update(cx, |ws, cx| {
            ws.agents.retain(|a| a.agent != antigravity());
            cx.notify();
        });
        trek.render(cx);
        assert!(trek.visible(cx, format!("account-{}", registry.key())));
        assert!(!trek.read(cx, |ws, _| ws.shadowed_by_cli(&registry)));
    });
}
