//! The sidebar's Usage card: up to three providers, picked on the card or in Settings (a fourth
//! is refused until one is unchecked), each agent's usage read on its own off the main thread
//! and again after a turn on it, only while the card shows it (the others' commands and models
//! are read without it), and what was read kept for the next launch.

mod common;

use common::{Trek, mock, open, run};
use gpui_kit::TestAppContext;
use std::cell::RefCell;
use std::rc::Rc;
use trek_agents::{AgentStatus, CommandKind, SlashCommand, UsageLimit};
use trek_app::workspace::Route;
use trek_app::workspace::SettingsPage;
use trek_core::AgentId;
use trek_core::RunState;
use trek_core::catalog::ModelInfo;
use trek_core::detect::{Availability, DetectedAgent};
use trek_core::settings::Settings;

fn devin() -> AgentId {
    AgentId::Acp("devin".into())
}

/// Claude Code and Codex installed and ready.
fn install(trek: &Trek, cx: &mut TestAppContext) {
    trek.update(cx, |ws, _| {
        for (agent, name) in [
            (AgentId::ClaudeCode, "Claude Code"),
            (AgentId::Codex, "Codex"),
        ] {
            ws.agents.push(DetectedAgent {
                agent,
                name: name.into(),
                path: None,
                version: None,
                availability: Availability::Ready,
                models: vec![],
                install_hint: None,
            });
        }
    });
}

fn plan(name: &str, percent: f32, resets_at: Option<i64>) -> AgentStatus {
    AgentStatus {
        plan: Some(name.into()),
        logged_in: true,
        limits: vec![UsageLimit {
            label: "5-hour limit".into(),
            percent,
            resets_at,
            window: "5h".into(),
        }],
        ..Default::default()
    }
}

fn row(agent: &AgentId) -> String {
    format!("usage-row-{}", agent.key())
}

fn pick(agent: &AgentId) -> String {
    format!("usage-pick-{}", agent.key())
}

fn shown(trek: &Trek, cx: &TestAppContext) -> Vec<AgentId> {
    trek.read(cx, |ws, _| ws.usage_shown())
}

#[test]
fn the_card_shows_up_to_three_providers_picked_on_it_and_refuses_a_fourth() {
    run(async |cx| {
        let trek = open(cx);
        install(&trek, cx);
        let now = trek.read(cx, |ws, _| ws.now());
        trek.update(cx, |ws, _| {
            for (agent, name) in [
                (AgentId::ClaudeCode, "Claude Max"),
                (AgentId::Codex, "ChatGPT Plus"),
                (devin(), "Devin Pro"),
            ] {
                ws.agent_status
                    .insert(agent.key(), plan(name, 40., Some(now + 3_600_000)));
            }
        });
        // Left to Trek: the first three with usage to show. The mock agent has none.
        assert_eq!(
            shown(&trek, cx),
            [AgentId::ClaudeCode, AgentId::Codex, devin()]
        );
        let all = trek.read(cx, |ws, _| ws.usage_providers());
        assert!(all.contains(&mock()) && all.len() > 3, "{all:?}");
        trek.click(cx, "usage");
        trek.render(cx);
        for a in [AgentId::ClaudeCode, AgentId::Codex, devin()] {
            assert!(trek.visible(cx, row(&a)), "{a:?}");
        }
        // "…" lists every provider, the ones shown checked.
        trek.click(cx, "usage-choose");
        trek.render(cx);
        assert!(trek.visible(cx, "usage-picker"));
        for a in &all {
            assert!(trek.visible(cx, pick(a)), "{a:?}");
        }
        assert!(
            !trek.visible(cx, row(&AgentId::ClaudeCode)),
            "the list stands in for the rows while picking"
        );
        // Three are shown: a fourth is refused, with a word, and nothing changes.
        trek.click(cx, pick(&mock()));
        trek.render(cx);
        assert!(trek.visible(cx, "usage-pick-hint"));
        assert_eq!(
            shown(&trek, cx),
            [AgentId::ClaudeCode, AgentId::Codex, devin()]
        );
        assert_eq!(
            trek.read(cx, |ws, _| ws.settings.usage.shown.clone()),
            None,
            "still automatic"
        );
        // One unchecked, the fourth goes in.
        trek.click(cx, pick(&AgentId::Codex));
        trek.click(cx, pick(&mock()));
        assert_eq!(shown(&trek, cx), [AgentId::ClaudeCode, mock(), devin()]);
        let picked = Some(vec![AgentId::ClaudeCode.key(), devin().key(), mock().key()]);
        assert_eq!(
            trek.read(cx, |ws, _| ws.settings.usage.shown.clone()),
            picked
        );
        assert_eq!(
            Settings::load().usage.shown,
            picked,
            "saved for the next launch"
        );
        // Done: only the picked ones are drawn.
        trek.click(cx, "usage-choose");
        trek.render(cx);
        assert!(
            trek.visible(cx, row(&AgentId::ClaudeCode))
                && trek.visible(cx, row(&mock()))
                && trek.visible(cx, row(&devin()))
        );
        assert!(!trek.visible(cx, row(&AgentId::Codex)));
        // Back to automatic from the list.
        trek.click(cx, "usage-choose");
        trek.click(cx, "usage-pick-auto");
        assert_eq!(trek.read(cx, |ws, _| ws.settings.usage.shown.clone()), None);
        assert_eq!(
            shown(&trek, cx),
            [AgentId::ClaudeCode, AgentId::Codex, devin()]
        );
        // Settings › General picks them too (further down the page).
        trek.click(cx, "usage");
        trek.update(cx, |ws, cx| {
            ws.navigate(Route::Settings(SettingsPage::General), cx)
        });
        trek.render(cx);
        assert!(trek.window(cx, |window, _| {
            gpui_kit::test::TestWindowExt::try_find(
                window,
                gpui_kit::ElementId::from("usage-shown"),
            )
            .is_some()
        }));
    });
}

#[test]
fn each_agent_is_read_on_its_own_off_the_main_thread_and_again_after_a_turn() {
    run(async |cx| {
        let trek = open(cx);
        install(&trek, cx);
        // Asked about its usage, each agent answers when the test says.
        type Answer = async_channel::Sender<Result<AgentStatus, String>>;
        let asked: Rc<RefCell<Vec<(AgentId, Answer)>>> = Rc::default();
        let calls = asked.clone();
        trek.update(cx, |ws, _| {
            // The mock agent's usage is on the card too, so it's read after its turn.
            ws.settings.usage.shown = Some(vec![
                AgentId::ClaudeCode.key(),
                AgentId::Codex.key(),
                mock().key(),
            ]);
            ws.usage_fetch = Some(Rc::new(move |agent, _, _| {
                let (tx, rx) = async_channel::bounded(1);
                calls.borrow_mut().push((agent.clone(), tx));
                rx
            }))
        });
        trek.update(cx, |ws, cx| ws.refresh_usage(cx));
        let answer = |agent: &AgentId, status: Result<AgentStatus, String>| {
            let tx = asked
                .borrow()
                .iter()
                .rev()
                .find(|(a, _)| a == agent)
                .map(|(_, tx)| tx.clone())
                .expect("asked");
            tx.try_send(status).unwrap();
        };
        // All asked at once, none answered yet: the main thread didn't wait on any.
        let who: Vec<AgentId> = asked.borrow().iter().map(|(a, _)| a.clone()).collect();
        assert!(
            who.contains(&AgentId::ClaudeCode) && who.contains(&AgentId::Codex),
            "{who:?}"
        );
        assert!(trek.read(cx, |ws, _| ws.usage_loading && ws.agent_status.is_empty()));
        // Codex answers first: its numbers show while Claude Code's read goes on.
        answer(&AgentId::Codex, Ok(plan("ChatGPT Plus", 12., None)));
        cx.run_until_parked();
        assert!(trek.read(
            cx,
            |ws, _| ws.agent_status.contains_key(&AgentId::Codex.key())
                && !ws.agent_status.contains_key(&AgentId::ClaudeCode.key())
        ));
        assert!(
            trek.read(cx, |ws, _| ws.usage_loading),
            "Claude Code is still being read"
        );
        answer(&AgentId::ClaudeCode, Err("claude timed out".into()));
        // The test's own agents have nothing to say.
        for (agent, tx) in asked.borrow().iter() {
            if !matches!(agent, AgentId::ClaudeCode | AgentId::Codex) {
                tx.try_send(Ok(AgentStatus::default())).unwrap();
            }
        }
        cx.run_until_parked();
        assert!(trek.read(cx, |ws, _| !ws.usage_loading));
        assert_eq!(
            trek.read(cx, |ws, _| ws.agent_status[&AgentId::ClaudeCode.key()]
                .error
                .clone())
                .as_deref(),
            // The card says it in a sentence; the error itself goes to the log.
            Some("Couldn't read its plan usage just now. Trek will try again shortly.")
        );
        // Asked again within 30 seconds: nothing is read.
        let before = asked.borrow().len();
        trek.update(cx, |ws, cx| ws.refresh_usage(cx));
        assert_eq!(asked.borrow().len(), before);
        // A turn ends: its agent's usage is read again, and today's tokens summed again.
        trek.update(cx, |ws, _| {
            ws.clock = trek_app::workspace::Clock::new(|| trek_core::store::now_ms() + 60_000)
        });
        let id = trek.send(cx, "explain the project");
        trek.wait_done(cx, &id, RunState::Idle).await;
        cx.run_until_parked();
        assert_eq!(
            asked.borrow()[before..]
                .iter()
                .map(|(a, _)| a.clone())
                .collect::<Vec<_>>(),
            [mock()],
            "only the agent that worked"
        );
        let today = trek.read(cx, |ws, _| {
            ws.usage_today.get(&mock().key()).map(|(n, _)| *n)
        });
        assert!(today.is_some_and(|n| n > 0), "{today:?}");
    });
}

#[test]
fn what_was_read_is_kept_and_shown_at_the_next_launch_until_read_again() {
    run(async |cx| {
        let trek = open(cx);
        install(&trek, cx);
        let now = trek.read(cx, |ws, _| ws.now());
        trek.update(cx, |ws, _| {
            ws.usage_fetch = Some(Rc::new(move |agent, _, _| {
                let (tx, rx) = async_channel::bounded(1);
                // The session window reset half an hour ago; the weekly one is a day off.
                let mut st = plan("Claude Max", 80., Some(now - 1_800_000));
                st.limits.push(UsageLimit {
                    label: "Weekly limit".into(),
                    percent: 30.,
                    resets_at: Some(now + 86_400_000),
                    window: "7d".into(),
                });
                let _ = tx.try_send(if *agent == AgentId::ClaudeCode {
                    Ok(st)
                } else {
                    Err("not this one".into())
                });
                rx
            }))
        });
        trek.update(cx, |ws, cx| ws.refresh_usage(cx));
        cx.run_until_parked();
        // Written off the main thread; the next launch reads it.
        let kept = trek_app::workspace::usage::load_snapshots();
        assert_eq!(
            kept.get(&AgentId::ClaudeCode.key())
                .and_then(|s| s.plan.clone())
                .as_deref(),
            Some("Claude Max")
        );
        assert!(
            !kept.contains_key(&AgentId::Codex.key()),
            "a failed read keeps nothing"
        );
        // As at a launch, before any agent has answered: what was kept shows, marked as such,
        // and a window that has reset since shows empty.
        trek.update(cx, |ws, _| {
            ws.agent_status.clear();
            ws.usage_cached = trek_app::workspace::usage::load_snapshots();
        });
        let rows = trek.read(cx, |ws, _| ws.usage_rows());
        let claude = rows
            .iter()
            .find(|r| r.agent == AgentId::ClaudeCode)
            .expect("a row for Claude Code");
        assert!(claude.as_of.is_some());
        assert_eq!(
            claude
                .limits
                .iter()
                .map(|l| (l.percent, l.resets_at.is_some()))
                .collect::<Vec<_>>(),
            [(0., false), (30., true)]
        );
        trek.click(cx, "usage");
        trek.render(cx);
        assert!(trek.visible(cx, row(&AgentId::ClaudeCode)));
    });
}

/// What a test agent says when asked: its commands and models always, its limits only when its
/// usage is asked for.
fn report(agent: &AgentId, with_usage: bool) -> AgentStatus {
    let key = agent.key();
    let mut st = if with_usage {
        plan("Live plan", 12., None)
    } else {
        AgentStatus {
            logged_in: true,
            ..Default::default()
        }
    };
    st.commands = vec![SlashCommand {
        name: format!("{key}-skill"),
        description: String::new(),
        kind: CommandKind::Skill,
    }];
    st.models = vec![ModelInfo {
        id: format!("{key}-model"),
        name: format!("{key} model"),
        efforts: vec![],
        tier: 0,
        fast: None,
        context: None,
        caps: None,
        about: None,
        older: false,
    }];
    st
}

type Asked = Rc<
    RefCell<
        Vec<(
            AgentId,
            bool,
            async_channel::Sender<Result<AgentStatus, String>>,
        )>,
    >,
>;

/// Every read asked for, with or without the usage, answered when the test says.
fn record(trek: &Trek, cx: &mut TestAppContext) -> Asked {
    let asked: Asked = Rc::default();
    let calls = asked.clone();
    trek.update(cx, |ws, _| {
        ws.usage_fetch = Some(Rc::new(move |agent, _, with_usage| {
            let (tx, rx) = async_channel::bounded(1);
            calls.borrow_mut().push((agent.clone(), with_usage, tx));
            rx
        }))
    });
    asked
}

/// The reads of `agent` so far: with its usage, and in all.
fn reads(asked: &Asked, agent: &AgentId) -> (usize, usize) {
    let all: Vec<bool> = asked
        .borrow()
        .iter()
        .filter(|(a, ..)| a == agent)
        .map(|(_, u, _)| *u)
        .collect();
    (all.iter().filter(|u| **u).count(), all.len())
}

/// Answer every read not answered yet.
fn answer_all(asked: &Asked, cx: &mut TestAppContext) {
    for (agent, with_usage, tx) in asked.borrow().iter() {
        let _ = tx.try_send(Ok(report(agent, *with_usage)));
    }
    cx.run_until_parked();
}

#[test]
fn choosing_an_agent_reads_its_limits_before_the_next_message() {
    use trek_app::workspace::Scope;
    run(async |cx| {
        let trek = open(cx);
        install(&trek, cx);
        let id = trek.send(cx, "hello");
        trek.wait_done(cx, &id, RunState::Idle).await;
        let asked = record(&trek, cx);
        trek.update(cx, |ws, cx| {
            let mut prefs = ws.chosen_prefs_in(&Scope::Main);
            prefs.agent = AgentId::Codex;
            ws.choose_prefs_in(&Scope::Main, prefs, cx);
        });
        assert_eq!(reads(&asked, &AgentId::Codex).0, 1);
        answer_all(&asked, cx);
    });
}

#[test]
fn only_the_providers_on_the_card_have_their_usage_read_the_others_commands_still_load() {
    run(async |cx| {
        let trek = open(cx);
        install(&trek, cx);
        let now = trek.read(cx, |ws, _| ws.now());
        // Only Codex is on the card. Claude Code said its plan's usage at the last launch.
        trek.update(cx, |ws, _| {
            ws.settings.usage.shown = Some(vec![AgentId::Codex.key()]);
            let kept = UsageLimit {
                label: "5-hour limit".into(),
                percent: 55.,
                resets_at: Some(now + 3_600_000),
                window: "5h".into(),
            };
            ws.usage_cached.insert(
                AgentId::ClaudeCode.key(),
                trek_app::workspace::usage::Snapshot {
                    read_at: now - 3_600_000,
                    plan: Some("Claude Max".into()),
                    limits: vec![kept],
                    ..Default::default()
                },
            );
        });
        let asked = record(&trek, cx);
        trek.update(cx, |ws, cx| ws.refresh_usage(cx));
        answer_all(&asked, cx);
        assert_eq!(
            reads(&asked, &AgentId::Codex),
            (1, 1),
            "on the card: its usage is read"
        );
        assert_eq!(
            reads(&asked, &AgentId::ClaudeCode),
            (0, 1),
            "off it: read without its usage"
        );
        assert_eq!(reads(&asked, &mock()), (0, 1));
        // Claude Code's commands and models load all the same; nothing of its usage is taken in.
        let claude = AgentId::ClaudeCode;
        assert!(trek.read(cx, |ws, _| {
            ws.slash_commands(&trek_app::workspace::Scope::Main, &claude)
                .iter()
                .any(|c| c.name == "claude-code-skill")
        }));
        assert!(trek.read(cx, |ws, _| {
            ws.models_for(&claude)
                .iter()
                .any(|m| m.id == "claude-code-model")
        }));
        assert!(
            trek.read(cx, |ws, _| ws.usage_status(&claude.key()).is_none()
                && ws.agent_status[&claude.key()].logged_in)
        );
        let kept = trek_app::workspace::usage::load_snapshots()
            .get(&claude.key())
            .map(|s| (s.plan.clone(), s.limits.len()));
        assert_eq!(
            kept,
            Some((Some("Claude Max".into()), 1)),
            "what the last launch kept stays"
        );

        // Later, on the card's cadence, after a turn, and when asked to read now: Codex again;
        // Claude Code and the mock agent not at all.
        trek.update(cx, |ws, _| {
            ws.clock = trek_app::workspace::Clock::new(|| trek_core::store::now_ms() + 60_000)
        });
        trek.update(cx, |ws, cx| ws.refresh_usage(cx));
        answer_all(&asked, cx);
        let id = trek.send(cx, "explain the project");
        trek.wait_done(cx, &id, RunState::Idle).await;
        answer_all(&asked, cx);
        trek.update(cx, |ws, cx| ws.refresh_usage_now(cx));
        answer_all(&asked, cx);
        assert_eq!(
            reads(&asked, &AgentId::Codex),
            (3, 3),
            "on the cadence, then asked for now"
        );
        assert_eq!(reads(&asked, &claude), (0, 1));
        assert_eq!(
            reads(&asked, &mock()),
            (0, 1),
            "its turn didn't read its usage"
        );
        // Its commands changed (a skill added): read again, still without its usage.
        trek.update(cx, |ws, cx| ws.refresh_commands(cx));
        answer_all(&asked, cx);
        assert_eq!(reads(&asked, &claude), (0, 2));

        // Claude Code goes on the card: read right away, what was kept shown meanwhile.
        trek.click(cx, "usage");
        trek.click(cx, "usage-choose");
        trek.click(cx, pick(&claude));
        assert_eq!(reads(&asked, &claude), (1, 3));
        let row_of = |trek: &Trek, cx: &TestAppContext| {
            trek.read(cx, |ws, _| {
                ws.usage_rows()
                    .into_iter()
                    .find(|r| r.agent == AgentId::ClaudeCode)
            })
            .expect("a row")
        };
        let before = row_of(&trek, cx);
        assert_eq!(
            (
                before.as_of,
                before.plan.as_deref(),
                before.limits[0].percent
            ),
            (Some(now - 3_600_000), Some("Claude Max"), 55.)
        );
        trek.click(cx, "usage-choose");
        trek.render(cx);
        assert!(trek.visible(cx, row(&claude)));
        answer_all(&asked, cx);
        let after = row_of(&trek, cx);
        assert_eq!(
            (after.as_of, after.plan.as_deref(), after.limits[0].percent),
            (None, Some("Live plan"), 12.)
        );
        // And after its turns from now on (the mock agent's, put on the card too).
        trek.click(cx, "usage");
        assert!(trek.update(cx, |ws, cx| ws.toggle_usage_shown(&mock(), cx)));
        answer_all(&asked, cx);
        assert_eq!(
            reads(&asked, &mock()),
            (1, 3),
            "its commands were read twice before"
        );
        trek.update(cx, |ws, _| {
            ws.clock = trek_app::workspace::Clock::new(|| trek_core::store::now_ms() + 120_000)
        });
        let id = trek.send(cx, "and again");
        trek.wait_done(cx, &id, RunState::Idle).await;
        answer_all(&asked, cx);
        assert_eq!(reads(&asked, &mock()), (2, 4));
    });
}

#[test]
fn picked_automatically_only_what_the_card_would_show_has_its_usage_read() {
    run(async |cx| {
        let trek = open(cx);
        install(&trek, cx);
        let asked = record(&trek, cx);
        trek.update(cx, |ws, cx| ws.refresh_usage(cx));
        answer_all(&asked, cx);
        // Claude Code and Codex report a plan's usage; the test's own agents have none to show.
        assert_eq!(shown(&trek, cx), [AgentId::ClaudeCode, AgentId::Codex]);
        assert_eq!(reads(&asked, &AgentId::ClaudeCode), (1, 1));
        assert_eq!(reads(&asked, &AgentId::Codex), (1, 1));
        assert_eq!(reads(&asked, &mock()), (0, 1));
        assert!(trek.read(cx, |ws, _| {
            ws.slash_commands(&trek_app::workspace::Scope::Main, &mock())
                .iter()
                .any(|c| c.name == format!("{}-skill", mock().key()))
        }));
        assert_eq!(
            shown(&trek, cx),
            [AgentId::ClaudeCode, AgentId::Codex],
            "read without its usage, the mock agent has none to show"
        );
    });
}

/// Against the user's own `claude` and `codex` (logged in to a plan), in a data folder of the
/// test's own: with Claude Code off the card its usage isn't asked for, yet its commands and
/// models load; put on the card, its usage is read. Sends no prompt. Not run by default:
/// `TREK_LIVE_AGENT=usage cargo test -p trek-app live_usage -- --ignored` (with `SHELL` pointing
/// at a script that puts logging shims of the CLIs first on the PATH, to see what was sent).
#[test]
#[ignore = "live: runs the installed claude and codex"]
fn live_usage_is_read_only_while_on_the_card() {
    assert!(
        std::env::var_os("TREK_LIVE_AGENT").is_some(),
        "needs TREK_LIVE_AGENT: the CLIs need the user's sign-in"
    );
    run(async |cx| {
        let trek = open(cx);
        install(&trek, cx);
        trek.update(cx, |ws, _| {
            ws.settings.usage.shown = Some(vec![AgentId::Codex.key()]);
            ws.usage_fetch = Some(Rc::new(|agent, cwd, with_usage| match agent {
                AgentId::ClaudeCode | AgentId::Codex => {
                    trek_app::workspace::usage::read_agent(agent, cwd, with_usage)
                }
                _ => {
                    let (tx, rx) = async_channel::bounded(1);
                    let _ = tx.try_send(Err("not read here".into()));
                    rx
                }
            }));
        });
        // The CLIs take seconds (Claude Code's usage, up to ten), more than the harness waits.
        async fn until(
            trek: &Trek,
            cx: &mut TestAppContext,
            what: &str,
            done: impl Fn(&trek_app::workspace::Workspace) -> bool,
        ) {
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
            loop {
                cx.run_until_parked();
                if trek.read(cx, |ws, _| done(ws)) {
                    return;
                }
                assert!(
                    std::time::Instant::now() < deadline,
                    "timed out waiting for {what}"
                );
                cx.background_executor
                    .timer(std::time::Duration::from_millis(20))
                    .await;
            }
        }
        let (claude, codex) = (AgentId::ClaudeCode, AgentId::Codex);
        let started = std::time::Instant::now();
        trek.update(cx, |ws, cx| ws.refresh_usage(cx));
        until(&trek, cx, "both to answer", |ws| {
            ws.agent_status.contains_key(&claude.key()) && ws.usage_status(&codex.key()).is_some()
        })
        .await;
        eprintln!("read in {:.2}s", started.elapsed().as_secs_f32());

        let st = trek.read(cx, |ws, _| ws.agent_status[&claude.key()].clone());
        assert!(
            st.logged_in && st.plan.is_some() && st.error.is_none(),
            "{:?} {:?}",
            st.plan,
            st.error
        );
        assert!(st.limits.is_empty(), "off the card: no usage");
        assert!(trek.read(cx, |ws, _| ws.usage_status(&claude.key()).is_none()));
        let commands = trek.read(cx, |ws, _| {
            ws.slash_commands(&trek_app::workspace::Scope::Main, &claude)
        });
        assert!(
            commands.iter().any(|c| c.kind == CommandKind::Skill)
                && commands.iter().any(|c| c.kind == CommandKind::Command),
            "{} commands",
            commands.len()
        );
        assert!(trek.read(cx, |ws, _| {
            ws.models_for(&claude)
                .iter()
                .any(|m| m.id.starts_with("claude-"))
        }));
        let st = trek.read(cx, |ws, _| ws.agent_status[&codex.key()].clone());
        assert!(st.logged_in && st.error.is_none(), "{:?}", st.error);
        assert!(
            !st.limits.is_empty() && st.limits.iter().all(|l| l.resets_at.is_some()),
            "{:?}",
            st.limits
        );
        assert!(!st.commands.is_empty() && !st.models.is_empty());
        eprintln!(
            "claude: {} commands, {} models; codex: {} limits, {} skills, {} models",
            commands.len(),
            trek.read(cx, |ws, _| ws.models_for(&claude).len()),
            st.limits.len(),
            st.commands.len(),
            st.models.len()
        );

        // On the card: read with its usage.
        let started = std::time::Instant::now();
        assert!(trek.update(cx, |ws, cx| ws.toggle_usage_shown(&claude, cx)));
        until(&trek, cx, "Claude Code's usage", |ws| {
            ws.usage_status(&claude.key()).is_some()
        })
        .await;
        eprintln!(
            "claude usage read in {:.2}s",
            started.elapsed().as_secs_f32()
        );
        let st = trek.read(cx, |ws, _| ws.agent_status[&claude.key()].clone());
        assert!(st.error.is_none(), "{:?}", st.error);
        assert!(
            st.limits.iter().any(|l| l.window == "5h")
                && st.limits.iter().any(|l| l.window == "7d"),
            "{:?}",
            st.limits
        );
        assert!(
            st.limits
                .iter()
                .all(|l| l.resets_at.is_some_and(|t| t > trek_core::store::now_ms()))
        );
        assert!(trek.read(cx, |ws, _| {
            !ws.slash_commands(&trek_app::workspace::Scope::Main, &claude)
                .is_empty()
        }));
    });
}

fn limit(label: &str, percent: f32) -> UsageLimit {
    UsageLimit {
        label: label.into(),
        percent,
        resets_at: None,
        window: "7d".into(),
    }
}

#[test]
fn the_footer_shows_the_usage_of_the_provider_in_use() {
    run(async |cx| {
        let trek = open(cx);
        install(&trek, cx);
        trek.update(cx, |ws, _| {
            // Claude: 25% of its 5 hours used, 60% of its week, none of Fable's week.
            ws.agent_status.insert(
                AgentId::ClaudeCode.key(),
                AgentStatus {
                    plan: Some("Claude Max".into()),
                    logged_in: true,
                    limits: vec![
                        limit("5-hour limit", 25.),
                        limit("Weekly limit", 60.),
                        limit("Weekly · Fable", 0.),
                    ],
                    ..Default::default()
                },
            );
            // Devin: 78% of its week, the most of any.
            ws.agent_status
                .insert(devin().key(), plan("Devin Pro", 78., None));
            ws.draft_prefs.agent = AgentId::ClaudeCode;
            ws.draft_prefs.model = Some("claude-opus-5-5".into());
        });
        let focus = |trek: &Trek, cx: &TestAppContext| {
            trek.read(cx, |ws, _| ws.usage_focus())
                .map(|(a, l)| (a, l.label, l.percent))
        };
        // On Opus, Claude's own nearest limit: its week (Fable's doesn't apply).
        assert_eq!(
            focus(&trek, cx),
            Some((AgentId::ClaudeCode, "Weekly limit".into(), 60.))
        );
        trek.render(cx);
        assert!(trek.visible(cx, "usage-agent"));
        // On Fable, Fable's week counts too; still Claude's.
        trek.update(cx, |ws, _| {
            ws.draft_prefs.model = Some("claude-fable-5-1".into())
        });
        assert_eq!(focus(&trek, cx).map(|f| f.0), Some(AgentId::ClaudeCode));
        // Devin in use: Devin's.
        trek.update(cx, |ws, _| ws.draft_prefs.agent = devin());
        assert_eq!(
            focus(&trek, cx),
            Some((devin(), "5-hour limit".into(), 78.))
        );
        // A provider with no limits to show: the nearest of any, by its logo.
        trek.update(cx, |ws, _| ws.draft_prefs.agent = AgentId::Codex);
        assert_eq!(focus(&trek, cx).map(|f| f.0), Some(devin()));
    });
}

/// Grok's plan still drives the footer when the card's three rows are other providers.
#[test]
fn the_footer_follows_grok_when_the_card_shows_other_providers() {
    run(async |cx| {
        let trek = open(cx);
        install(&trek, cx);
        let grok = AgentId::Acp("grok".into());
        trek.update(cx, |ws, _| {
            ws.settings.usage.shown = Some(vec![
                AgentId::ClaudeCode.key(),
                AgentId::Codex.key(),
                devin().key(),
            ]);
            ws.agent_status
                .insert(AgentId::ClaudeCode.key(), plan("Claude Max", 20., None));
            ws.agent_status
                .insert(devin().key(), plan("Devin Pro", 78., None));
            ws.agent_status.insert(
                grok.key(),
                AgentStatus {
                    plan: Some("SuperGrok".into()),
                    logged_in: true,
                    limits: vec![limit("Weekly limit", 42.)],
                    ..Default::default()
                },
            );
            ws.draft_prefs.agent = grok.clone();
        });
        assert!(
            !shown(&trek, cx).contains(&grok),
            "Grok stays off the card's three"
        );
        assert_eq!(
            trek.read(cx, |ws, _| ws.usage_focus())
                .map(|(a, l)| (a, l.label, l.percent)),
            Some((grok, "Weekly limit".into(), 42.))
        );
    });
}

/// A slow answer from Claude Code about its plan's usage leaves the last reading on the card, said
/// to be the last, rather than blank meters and an error.
#[test]
fn a_usage_read_that_runs_late_keeps_the_last_reading() {
    run(async |cx| {
        let trek = open(cx);
        install(&trek, cx);
        let answers: Rc<RefCell<Vec<Result<AgentStatus, String>>>> = Rc::new(RefCell::new(vec![
            Ok(AgentStatus {
                plan: Some("Claude Max".into()),
                logged_in: true,
                limits: vec![UsageLimit {
                    label: "5-hour limit".into(),
                    percent: 40.0,
                    resets_at: None,
                    window: "5h".into(),
                }],
                ..Default::default()
            }),
            Ok(AgentStatus {
                plan: Some("Claude Max".into()),
                logged_in: true,
                error: Some(trek_agents::USAGE_LATE.into()),
                ..Default::default()
            }),
        ]));
        let given = answers.clone();
        trek.update(cx, |ws, _| {
            ws.settings.usage.shown = Some(vec![AgentId::ClaudeCode.key()]);
            ws.usage_fetch = Some(Rc::new(move |agent, _, with_usage| {
                let (tx, rx) = async_channel::bounded(1);
                let status =
                    if *agent == AgentId::ClaudeCode && with_usage && !given.borrow().is_empty() {
                        given.borrow_mut().remove(0)
                    } else {
                        Ok(AgentStatus::default())
                    };
                let _ = tx.try_send(status);
                rx
            }))
        });
        trek.update(cx, |ws, cx| ws.refresh_usage_now(cx));
        cx.run_until_parked();
        let first = trek
            .read(cx, |ws, _| {
                ws.usage_status(&AgentId::ClaudeCode.key()).cloned()
            })
            .expect("a status");
        assert_eq!(first.limits.len(), 1);
        trek.update(cx, |ws, cx| ws.refresh_usage_now(cx));
        cx.run_until_parked();
        let st = trek
            .read(cx, |ws, _| {
                ws.usage_status(&AgentId::ClaudeCode.key()).cloned()
            })
            .expect("a status");
        assert_eq!(st.limits.len(), 1, "the last reading stays");
        assert_eq!(st.error, None, "one miss says nothing");
        assert!(answers.borrow().is_empty(), "both answers were used");
    });
}

const HOUR: i64 = 3_600_000;
const MINUTE: i64 = 60_000;

/// A plan of `limits`: each its label, its hours, how long until it resets and how much is used.
fn plan_of(now: i64, limits: &[(&str, i64, i64, f32)]) -> AgentStatus {
    AgentStatus {
        plan: Some("Plan".into()),
        logged_in: true,
        limits: limits
            .iter()
            .map(|(label, hours, left, percent)| UsageLimit {
                label: (*label).into(),
                percent: *percent,
                resets_at: Some(now + left),
                window: format!("{hours}h"),
            })
            .collect(),
        ..Default::default()
    }
}

/// Under the card's title: how long the plan in use lasts at its pace, and who has the most room
/// once it's low.
#[test]
fn the_usage_card_says_how_long_the_plan_in_use_lasts() {
    use trek_agents::limits::Outlook;
    run(async |cx| {
        let trek = open(cx);
        install(&trek, cx);
        let now = trek.read(cx, |ws, _| ws.now());
        let claude = |trek: &Trek, cx: &mut TestAppContext, left: i64, percent: f32| {
            let week = ("Weekly limit", 168, 76 * HOUR, 41.);
            let fable = ("Weekly · Fable", 168, 76 * HOUR, 90.);
            let st = plan_of(now, &[("5-hour limit", 5, left, percent), week, fable]);
            trek.update(cx, |ws, cx| {
                ws.agent_status.insert(AgentId::ClaudeCode.key(), st);
                ws.limits_read(&AgentId::ClaudeCode, None, now, cx);
                cx.notify();
            });
        };
        trek.update(cx, |ws, cx| {
            ws.draft_prefs.agent = AgentId::ClaudeCode;
            ws.draft_prefs.model = Some("claude-opus-5-5".into());
            ws.agent_status.insert(
                AgentId::Codex.key(),
                plan_of(
                    now,
                    &[
                        ("5-hour limit", 5, 202 * MINUTE, 12.),
                        ("Weekly limit", 168, 120 * HOUR, 18.),
                    ],
                ),
            );
            ws.limits_read(&AgentId::Codex, None, now, cx);
            // More room still, but Devin isn't installed here: nobody can go on with it.
            ws.agent_status
                .insert(devin().key(), plan("Devin Pro", 5., None));
            ws.limits_read(&devin(), None, now, cx);
        });
        let says = |trek: &Trek, cx: &TestAppContext| trek.read(cx, |ws, _| ws.usage_summary());
        let name = || "Claude Code".to_string();
        let codex = Some(("Codex".to_string(), 82.));

        // Running out before it resets, and low: and Codex by its fullest limit.
        claude(&trek, cx, 91 * MINUTE, 81.);
        let said = says(&trek, cx).expect("running out");
        let Some((of, Outlook::RunsOut(at))) = said.outlook else {
            panic!("{said:?}");
        };
        assert_eq!((of, (at - now) / MINUTE), (name(), 49));
        assert_eq!(said.most_room, codex);
        trek.render(cx);
        trek.click(cx, "usage");
        trek.render(cx);
        assert!(trek.visible(cx, "usage-outlook") && trek.visible(cx, "usage-most-room"));
        // Not over the list of providers to pick from.
        trek.click(cx, "usage-choose");
        trek.render(cx);
        assert!(!trek.visible(cx, "usage-outlook"));
        trek.click(cx, "usage-choose");

        // It lasts: that alone (Fable's own week, nearly full, isn't Opus's).
        claude(&trek, cx, 142 * MINUTE, 42.);
        let said = says(&trek, cx).expect("lasting");
        assert_eq!(said.outlook, Some((name(), Outlook::Lasts)));
        assert_eq!(said.most_room, None);

        // The window only just began: nothing, and no empty line.
        claude(&trek, cx, 291 * MINUTE, 3.);
        assert_eq!(says(&trek, cx), None);
        trek.render(cx);
        assert!(trek.visible(cx, "usage-card") && !trek.visible(cx, "usage-outlook"));

        // Used up: when it opens, and where to go meanwhile.
        claude(&trek, cx, 72 * MINUTE, 100.);
        let said = says(&trek, cx).expect("out");
        let until = Outlook::Out(Some(now + 72 * MINUTE));
        assert_eq!(said.outlook, Some((name(), until)));
        assert_eq!(said.most_room, codex);

        // Fable in use: its own week is what runs out, by its name.
        claude(&trek, cx, 142 * MINUTE, 42.);
        trek.update(cx, |ws, _| {
            ws.draft_prefs.model = Some("claude-fable-5-1".into())
        });
        let said = says(&trek, cx).expect("Fable's");
        assert!(
            matches!(&said.outlook, Some((of, Outlook::RunsOut(_))) if of == "Fable"),
            "{said:?}"
        );

        // Codex lower still: nobody has more.
        claude(&trek, cx, 91 * MINUTE, 81.);
        trek.update(cx, |ws, _| {
            ws.draft_prefs.model = Some("claude-opus-5-5".into());
            ws.agent_status
                .insert(AgentId::Codex.key(), plan("ChatGPT Plus", 95., None));
        });
        assert_eq!(says(&trek, cx).expect("still").most_room, None);
    });
}

/// The sentence is about the account in use, and names it; the one with the most room may be the
/// same agent's other one. Figures kept from long ago say nothing of the pace.
#[test]
fn the_usage_sentence_names_the_account_and_leaves_old_figures_alone() {
    use trek_agents::limits::Outlook;
    use trek_app::workspace::usage::Snapshot;
    run(async |cx| {
        let trek = open(cx);
        install(&trek, cx);
        let now = trek.read(cx, |ws, _| ws.now());
        let low = plan_of(now, &[("5-hour limit", 5, 91 * MINUTE, 81.)]);
        let roomy = plan_of(now, &[("5-hour limit", 5, 142 * MINUTE, 10.)]);
        let work = trek.update(cx, |ws, cx| {
            let id = ws
                .add_account(&AgentId::ClaudeCode, cx)
                .expect("an account");
            ws.rename_account(&id, "Work", cx);
            ws.draft_prefs.agent = AgentId::ClaudeCode;
            ws.draft_prefs.model = Some("claude-opus-5-5".into());
            ws.agent_status
                .insert(AgentId::ClaudeCode.key(), roomy.clone());
            ws.accounts.status.insert(id.clone(), low.clone());
            ws.draft_prefs.account = Some(id.clone());
            for account in [None, Some(id.as_str())] {
                ws.limits_read(&AgentId::ClaudeCode, account, now, cx);
            }
            id
        });
        let says = |trek: &Trek, cx: &TestAppContext| trek.read(cx, |ws, _| ws.usage_summary());
        let said = says(&trek, cx).expect("the account's");
        assert!(
            matches!(&said.outlook, Some((of, Outlook::RunsOut(_))) if of == "Claude Code (Work)"),
            "{said:?}"
        );
        assert_eq!(said.most_room, Some(("Claude Code (Default)".into(), 90.)));

        // The same figures, read two hours ago in an earlier run.
        let kept = |limits: &AgentStatus, ago: i64| Snapshot {
            read_at: now - ago,
            plan: limits.plan.clone(),
            limits: limits.limits.clone(),
            ..Default::default()
        };
        trek.update(cx, |ws, _| {
            ws.accounts.status.remove(&work);
            ws.accounts
                .cached
                .insert(work.clone(), kept(&low, 2 * HOUR));
        });
        let said = says(&trek, cx).expect("low all the same");
        assert_eq!(said.outlook, None, "no pace from old figures");
        assert!(said.most_room.is_some());
        // Used up until later today holds, however old.
        let mut out = low.clone();
        out.limits[0].percent = 100.;
        trek.update(cx, |ws, _| {
            ws.accounts
                .cached
                .insert(work.clone(), kept(&out, 2 * HOUR));
        });
        let said = says(&trek, cx).expect("out");
        assert!(matches!(said.outlook, Some((_, Outlook::Out(Some(_))))));
        // A plan whose figures are that old isn't where to go.
        trek.update(cx, |ws, _| {
            ws.agent_status.remove(&AgentId::ClaudeCode.key());
            ws.usage_cached
                .insert(AgentId::ClaudeCode.key(), kept(&roomy, 2 * HOUR));
        });
        assert_eq!(says(&trek, cx).expect("out").most_room, None);
    });
}

/// A reading of `limits` for the mock agent, read at `now`, and a thread of its.
async fn mock_read(
    trek: &Trek,
    cx: &mut TestAppContext,
    now: i64,
    limits: &[(&str, i64, i64, f32)],
) -> String {
    let id = trek.send(cx, "hello");
    trek.wait_done(cx, &id, RunState::Idle).await;
    mock_says(trek, cx, now, limits);
    id
}

fn mock_says(trek: &Trek, cx: &mut TestAppContext, now: i64, limits: &[(&str, i64, i64, f32)]) {
    let st = plan_of(now, limits);
    trek.update(cx, |ws, cx| {
        ws.agent_status.insert(mock().key(), st);
        ws.limits_read(&mock(), None, now, cx);
        cx.notify();
    });
}

/// A limit that stopped a thread is out, whatever the last reading said of it: until it resets,
/// or a newer reading shows room.
#[test]
fn the_usage_sentence_says_out_at_a_limit_a_thread_met() {
    use trek_agents::AgentEvent;
    use trek_agents::limits::Outlook;
    use trek_app::workspace::Clock;
    use trek_core::limit::LimitScope;
    run(async |cx| {
        let trek = open(cx);
        let now = trek.read(cx, |ws, _| ws.now());
        let at = |trek: &Trek, cx: &mut TestAppContext, later: i64| {
            trek.update(cx, |ws, _| ws.clock = Clock::new(move || now + later));
        };
        at(&trek, cx, 0);
        let fine = [
            ("5-hour limit", 5, 142 * MINUTE, 42.),
            ("Weekly limit", 168, 76 * HOUR, 41.),
        ];
        let id = mock_read(&trek, cx, now, &fine).await;
        let outlook = |trek: &Trek, cx: &TestAppContext| {
            trek.read(cx, |ws, _| ws.usage_summary())
                .and_then(|s| s.outlook)
                .map(|(_, outlook)| outlook)
        };
        assert_eq!(outlook(&trek, cx), Some(Outlook::Lasts));

        let hit = |trek: &Trek, cx: &mut TestAppContext, scope, resets_at| {
            trek.update(cx, |ws, cx| {
                let message = "You've hit your limit".to_string();
                let events = vec![
                    AgentEvent::LimitReached {
                        message: message.clone(),
                        resets_at,
                        scope,
                    },
                    AgentEvent::TurnComplete {
                        error: Some(message.into()),
                    },
                ];
                ws.apply_events(&id, events, cx);
                assert!(ws.pause(&id).is_some(), "paused at the limit");
            });
        };
        let reset = now + 142 * MINUTE;
        hit(&trek, cx, LimitScope::Session, Some(reset));
        assert_eq!(outlook(&trek, cx), Some(Outlook::Out(Some(reset))));
        // Called off: the thread is free, the plan is as used up as before.
        trek.update(cx, |ws, cx| ws.end_pause(&id, false, cx));
        assert_eq!(outlook(&trek, cx), Some(Outlook::Out(Some(reset))));
        // A newer reading that still has it nearly full is no news of a reset; one with room is.
        at(&trek, cx, 5 * MINUTE);
        let nearly = [("5-hour limit", 5, 137 * MINUTE, 97.), fine[1]];
        mock_says(&trek, cx, now + 5 * MINUTE, &nearly);
        assert!(matches!(outlook(&trek, cx), Some(Outlook::Out(Some(_)))));
        at(&trek, cx, 6 * MINUTE);
        let room = [("5-hour limit", 5, 136 * MINUTE, 12.), fine[1]];
        mock_says(&trek, cx, now + 6 * MINUTE, &room);
        assert_eq!(outlook(&trek, cx), Some(Outlook::Lasts));

        // One nobody knows the reset of: out, with no time.
        hit(&trek, cx, LimitScope::Other, None);
        assert_eq!(outlook(&trek, cx), Some(Outlook::Out(None)));
        // So it is after a restart, while the thread still waits.
        trek.update(cx, |ws, _| ws.accounts = Default::default());
        assert_eq!(outlook(&trek, cx), Some(Outlook::Out(None)));

        // Past its reset, it's open again.
        at(&trek, cx, 143 * MINUTE);
        assert_eq!(outlook(&trek, cx), None);
    });
}

/// What a running turn says of a window counts from when it said it: the time the plan runs out
/// stays put as the minutes go by, and an old word says nothing. Nor does one of unknown age.
#[test]
fn a_reading_changed_by_a_turn_ages_from_then() {
    use trek_agents::limits::Outlook;
    use trek_agents::{AgentEvent, LimitScope};
    use trek_app::workspace::Clock;
    run(async |cx| {
        let trek = open(cx);
        let now = trek.read(cx, |ws, _| ws.now());
        let at = |trek: &Trek, cx: &mut TestAppContext, later: i64| {
            trek.update(cx, |ws, _| ws.clock = Clock::new(move || now + later));
        };
        at(&trek, cx, 0);
        let session = [("5-hour limit", 5, 142 * MINUTE, 42.)];
        let id = mock_read(&trek, cx, now, &session).await;
        let outlook = |trek: &Trek, cx: &TestAppContext| {
            trek.read(cx, |ws, _| ws.usage_summary())
                .and_then(|s| s.outlook)
                .map(|(_, outlook)| outlook)
        };
        at(&trek, cx, 10 * MINUTE);
        let used = |trek: &Trek, cx: &mut TestAppContext, percent| {
            let said = AgentEvent::LimitUsed {
                scope: LimitScope::Session,
                percent,
                resets_at: Some(now + 142 * MINUTE),
            };
            trek.update(cx, |ws, cx| ws.apply_events(&id, vec![said], cx));
        };
        used(&trek, cx, 81.);
        let Some(Outlook::RunsOut(end)) = outlook(&trek, cx) else {
            panic!("running out");
        };
        at(&trek, cx, 20 * MINUTE);
        assert_eq!(outlook(&trek, cx), Some(Outlook::RunsOut(end)));
        at(&trek, cx, 41 * MINUTE);
        assert_eq!(outlook(&trek, cx), None, "said half an hour ago");
        // Said again, the same: it's news of now.
        used(&trek, cx, 81.);
        assert!(matches!(outlook(&trek, cx), Some(Outlook::RunsOut(at)) if at > end));

        // Nobody knows when this was read.
        trek.update(cx, |ws, _| {
            ws.agent_status.insert(
                devin().key(),
                plan_of(now, &[("5-hour limit", 5, 142 * MINUTE, 42.)]),
            );
            ws.draft_prefs.agent = devin();
        });
        trek.update(cx, |ws, cx| ws.navigate(Route::Draft { project: None }, cx));
        assert_eq!(trek.read(cx, |ws, _| ws.usage_in_use().0), devin());
        assert_eq!(outlook(&trek, cx), None, "unknown");
    });
}

/// Claude Code, Codex and the mock agent are here; a thread of the mock's, idle, on screen.
async fn mock_thread(trek: &Trek, cx: &mut TestAppContext) -> String {
    install(trek, cx);
    let id = trek.send(cx, "hello");
    trek.wait_done(cx, &id, RunState::Idle).await;
    id
}

/// A limit in `scope` stopped thread `id`.
fn meets(
    trek: &Trek,
    cx: &mut TestAppContext,
    id: &str,
    scope: trek_core::limit::LimitScope,
    resets_at: Option<i64>,
) {
    use trek_agents::AgentEvent;
    trek.update(cx, |ws, cx| {
        let message = "You've hit your limit".to_string();
        let events = vec![
            AgentEvent::LimitReached {
                message: message.clone(),
                resets_at,
                scope,
            },
            AgentEvent::TurnComplete {
                error: Some(message.into()),
            },
        ];
        ws.apply_events(id, events, cx);
        assert!(ws.pause(id).is_some(), "paused at the limit");
    });
}

fn outlook_said(
    trek: &Trek,
    cx: &TestAppContext,
) -> Option<(String, trek_agents::limits::Outlook)> {
    trek.read(cx, |ws, _| ws.usage_summary())
        .and_then(|s| s.outlook)
}

/// A limit met before anything was read of the plan is said all the same, and of that plan: not
/// of another agent's, nor of the agent's normal login when the thread runs on an added account.
#[test]
fn a_limit_met_before_any_reading_is_said_of_its_own_plan() {
    use trek_agents::limits::Outlook;
    use trek_core::limit::LimitScope;
    run(async |cx| {
        let trek = open(cx);
        let id = mock_thread(&trek, cx).await;
        let now = trek.read(cx, |ws, _| ws.now());
        assert_eq!(outlook_said(&trek, cx), None);
        let reset = now + 142 * MINUTE;
        meets(&trek, cx, &id, LimitScope::Session, Some(reset));
        let out = Some((mock().display_name(), Outlook::Out(Some(reset))));
        assert_eq!(outlook_said(&trek, cx), out, "nothing read at all");

        let room = plan_of(now, &[("5-hour limit", 5, 142 * MINUTE, 42.)]);
        trek.update(cx, |ws, cx| {
            ws.agent_status.insert(AgentId::Codex.key(), room.clone());
            ws.limits_read(&AgentId::Codex, None, now, cx);
        });
        assert_eq!(outlook_said(&trek, cx), out, "only Codex was read");
    });
    run(async |cx| {
        let trek = open(cx);
        let id = mock_thread(&trek, cx).await;
        let now = trek.read(cx, |ws, _| ws.now());
        mock_says(&trek, cx, now, &[("5-hour limit", 5, 142 * MINUTE, 42.)]);
        trek.update(cx, |ws, cx| {
            let work = ws.add_account(&mock(), cx).expect("an account");
            ws.rename_account(&work, "Work", cx);
            let thread = ws.threads.iter_mut().find(|t| t.id == id);
            thread.expect("the thread").account = Some(work);
        });
        let reset = now + 100 * MINUTE;
        meets(&trek, cx, &id, LimitScope::Session, Some(reset));
        let (name, outlook) = outlook_said(&trek, cx).expect("out");
        assert_eq!(outlook, Outlook::Out(Some(reset)));
        assert!(name.contains("Work"), "{name}");
    });
}

/// With no model picked, the agent's default is the one in use: its own limit counts.
#[test]
fn a_limit_the_default_model_met_counts_with_none_picked() {
    use trek_agents::limits::Outlook;
    use trek_core::limit::LimitScope;
    run(async |cx| {
        let trek = open(cx);
        let id = mock_thread(&trek, cx).await;
        let now = trek.read(cx, |ws, _| ws.now());
        mock_says(&trek, cx, now, &[("5-hour limit", 5, 142 * MINUTE, 42.)]);
        let model = trek.update(cx, |ws, _| {
            let thread = ws.threads.iter_mut().find(|t| t.id == id);
            thread.expect("the thread").model = None;
            ws.default_model_for(&mock()).expect("a default").id
        });
        let outlook = |trek: &Trek, cx: &TestAppContext| outlook_said(trek, cx).map(|(_, o)| o);
        assert_eq!(outlook(&trek, cx), Some(Outlook::Lasts));
        let reset = now + 30 * HOUR;
        meets(
            &trek,
            cx,
            &id,
            LimitScope::Model("another model".into()),
            Some(reset),
        );
        assert_eq!(outlook(&trek, cx), Some(Outlook::Lasts), "not in use");
        meets(&trek, cx, &id, LimitScope::Model(model), Some(reset));
        assert_eq!(outlook(&trek, cx), Some(Outlook::Out(Some(reset))));
    });
}

/// Threads that met one limit may have been told different times: it's out until the last,
/// whoever met it first, and one that was told none changes nothing.
#[test]
fn a_limit_met_twice_is_out_until_the_later_reset() {
    use trek_agents::limits::Outlook;
    use trek_core::limit::LimitScope;
    let mut wrong = vec![];
    for times in [[142, 90], [90, 142]] {
        for named in [true, false] {
            run(async |cx| {
                let trek = open(cx);
                let first = mock_thread(&trek, cx).await;
                let now = trek.read(cx, |ws, _| ws.now());
                // In the reading, and not.
                let read = match named {
                    true => ("5-hour limit", 5, 60 * MINUTE, 42.),
                    false => ("Daily limit", 24, 60 * MINUTE, 42.),
                };
                mock_says(&trek, cx, now, &[read]);
                trek.update(cx, |ws, cx| {
                    ws.navigate(Route::Draft { project: None }, cx);
                });
                let second = trek.send(cx, "hello again");
                trek.wait_done(cx, &second, RunState::Idle).await;
                trek.update(cx, |ws, cx| {
                    ws.navigate(Route::Draft { project: None }, cx);
                });
                let third = trek.send(cx, "and again");
                trek.wait_done(cx, &third, RunState::Idle).await;
                let met = [Some(times[0]), Some(times[1]), None];
                for (id, minutes) in [&first, &second, &third].into_iter().zip(met) {
                    let at = minutes.map(|m: i64| now + m * MINUTE);
                    meets(&trek, cx, id, LimitScope::Session, at);
                }
                let (_, outlook) = outlook_said(&trek, cx).expect("out");
                let last = now + 142 * MINUTE;
                if outlook != Outlook::Out(Some(last)) {
                    let minutes = match outlook {
                        Outlook::Out(at) => at.map(|at| (at - now) / MINUTE),
                        _ => None,
                    };
                    wrong.push((times, named, minutes));
                }
            });
        }
    }
    assert!(
        wrong.is_empty(),
        "(told, in the reading, out for): {wrong:?}"
    );
}
