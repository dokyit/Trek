//! A bot's scheduled runs, through the workspace: each is written down before it starts, and a bot
//! runs on the agent it's set to or not at all.

mod common;

use common::{Trek, mock, open, run};
use gpui_kit::TestAppContext;
use trek_app::workspace::bots::NewTrekBot;
use trek_core::bots::access::{Access, Conn};
use trek_core::bots::{Schedule, TrekBot, store};
use trek_core::{AgentId, catalog, desk};

/// The bots' file can't be written while this is here, as on a full disk.
struct Unwritable(std::path::PathBuf);

impl Unwritable {
    fn new() -> Self {
        let list = store::dir().join("bots.json");
        std::fs::rename(&list, list.with_extension("kept")).unwrap();
        std::fs::create_dir_all(list.join("in the way")).unwrap();
        Unwritable(list)
    }
}

impl Drop for Unwritable {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
        let _ = std::fs::rename(self.0.with_extension("kept"), &self.0);
    }
}

/// A bot on the mock agent that `set` changes, made long ago.
fn bot(trek: &Trek, cx: &mut TestAppContext, set: impl FnOnce(&mut TrekBot)) -> String {
    trek.update(cx, |ws, cx| {
        let new = NewTrekBot {
            name: "Quill".into(),
            agent: Some(mock()),
            ..Default::default()
        };
        let id = ws.bot_add_trek(new, cx).expect("a bot");
        let b = (ws.bots.bots.iter_mut()).find(|b| b.id == id).unwrap();
        b.created = 0;
        set(b.trek.as_mut().unwrap());
        id
    })
}

/// A run every day, due since long ago.
fn daily(t: &mut TrekBot) {
    t.schedule = Some(Schedule::Day { hour: 0, minute: 0 });
    t.routine = "mock:say Done.".into();
}

fn tick(trek: &Trek, cx: &mut TestAppContext) {
    trek.update(cx, |ws, cx| ws.bots_tick(cx));
}

fn made(trek: &Trek, cx: &TestAppContext, id: &str) -> TrekBot {
    trek.read(cx, |ws, _| ws.bot(id).unwrap().trek.clone().unwrap())
}

/// What bot `id` says is wrong, and how often something was.
fn wrong(trek: &Trek, cx: &TestAppContext, id: &str) -> (Option<String>, usize) {
    trek.read(cx, |ws, _| {
        let log = ws.bots.log(id);
        (
            ws.bots.errors.get(id).map(ToString::to_string),
            log.map_or(0, |l| l.activity.iter().filter(|a| a.failed).count()),
        )
    })
}

#[test]
fn a_run_that_cant_be_written_down_waits_and_happens_once() {
    run(async |cx| {
        let trek = open(cx);
        let id = bot(&trek, cx, daily);
        let full = Unwritable::new();
        tick(&trek, cx);
        tick(&trek, cx);
        let t = made(&trek, cx, &id);
        assert!(t.threads.is_empty(), "nothing started");
        assert_eq!(t.last_run, None, "it's still due");
        let (why, times) = wrong(&trek, cx, &id);
        assert!(why.unwrap().contains("couldn't write that down"));
        assert_eq!(times, 1, "said once, not each tick");
        drop(full);
        tick(&trek, cx);
        tick(&trek, cx);
        let t = made(&trek, cx, &id);
        assert_eq!(t.threads.len(), 1);
        assert!(t.last_run.is_some());
        assert_eq!(wrong(&trek, cx, &id), (None, 1), "it's put right");
    });
}

#[test]
fn a_weekly_check_that_cant_be_written_down_waits_too() {
    run(async |cx| {
        let trek = open(cx);
        let id = bot(&trek, cx, |t| {
            let mut access = Access::safe();
            access.set(desk::CV, true);
            assert!(access.has(Conn::named(desk::CV)));
            t.access = Some(access);
        });
        trek.update(cx, |ws, cx| {
            ws.bot_set_weekly(&id, true, cx);
            let b = (ws.bots.bots.iter_mut()).find(|b| b.id == id).unwrap();
            b.trek.as_mut().unwrap().weekly.as_mut().unwrap().last = 0;
        });
        let full = Unwritable::new();
        tick(&trek, cx);
        let t = made(&trek, cx, &id);
        assert!(t.threads.is_empty(), "nothing started");
        assert_eq!(t.weekly.unwrap().last, 0, "it's still due");
        drop(full);
        tick(&trek, cx);
        tick(&trek, cx);
        assert_eq!(made(&trek, cx, &id).threads.len(), 1);
    });
}

/// The bot's own agent is turned off, and the composer is on another that's ready.
fn off(trek: &Trek, cx: &mut TestAppContext, off: bool) {
    trek.update(cx, |ws, _| {
        ws.draft_prefs.agent = AgentId::Direct(catalog::MOCK_RELAY_PROVIDER.into());
        ws.settings.disabled_agents = match off {
            true => vec![mock().key()],
            false => vec![],
        };
        assert_eq!(ws.ready_agents().contains(&mock()), !off);
        assert!(ws.ready_agents().contains(&ws.draft_prefs.agent));
    });
}

#[test]
fn a_bot_whose_agent_isnt_ready_waits_and_never_takes_another() {
    run(async |cx| {
        let trek = open(cx);
        let id = bot(&trek, cx, daily);
        off(&trek, cx, true);
        let threads = trek.read(cx, |ws, _| ws.threads.len());
        tick(&trek, cx);
        tick(&trek, cx);
        assert_eq!(trek.read(cx, |ws, _| ws.threads.len()), threads);
        assert_eq!(made(&trek, cx, &id).last_run, None, "the run waits");
        let (why, times) = wrong(&trek, cx, &id);
        let why = why.expect("it says why");
        assert!(why.contains(&mock().display_name()), "{why}");
        assert_eq!(times, 1, "said once, not each tick");

        // Nor for what the owner writes, which goes back in the composer.
        trek.update(cx, |ws, cx| {
            ws.bot_send(&id, None, "Hello".into(), vec![], cx)
        });
        assert_eq!(trek.read(cx, |ws, _| ws.threads.len()), threads);
        let unsent = trek.read(cx, |ws, _| ws.bots.unsent.get(&id).cloned());
        assert_eq!(unsent.as_deref(), Some("Hello"));

        // Ready again: it runs once, on its own.
        off(&trek, cx, false);
        tick(&trek, cx);
        tick(&trek, cx);
        let t = made(&trek, cx, &id);
        assert_eq!(t.threads.len(), 1);
        let agent = trek.read(cx, |ws, _| ws.thread(&t.threads[0]).unwrap().agent.clone());
        assert_eq!(agent, mock());
        assert_eq!(wrong(&trek, cx, &id).0, None, "it's put right");
    });
}

#[test]
fn what_a_run_waited_for_goes_when_nothing_waits_any_more() {
    run(async |cx| {
        let trek = open(cx);
        let id = bot(&trek, cx, daily);
        off(&trek, cx, true);
        tick(&trek, cx);
        assert!(wrong(&trek, cx, &id).0.is_some());
        // Its schedule is turned off: there's no run to wait.
        let schedule = made(&trek, cx, &id).schedule;
        let set = |trek: &Trek, cx: &mut TestAppContext, to| {
            trek.update(cx, |ws, _| {
                let b = (ws.bots.bots.iter_mut()).find(|b| b.id == id).unwrap();
                b.trek.as_mut().unwrap().schedule = to;
            })
        };
        set(&trek, cx, None);
        tick(&trek, cx);
        assert_eq!(wrong(&trek, cx, &id), (None, 1));
        // The next one that waits is said again.
        set(&trek, cx, schedule);
        tick(&trek, cx);
        assert!(wrong(&trek, cx, &id).0.is_some());
        assert_eq!(wrong(&trek, cx, &id).1, 2);
    });
}

#[test]
fn a_thread_on_another_agent_isnt_gone_on_with_while_the_bots_own_isnt_ready() {
    run(async |cx| {
        let trek = open(cx);
        let id = bot(&trek, cx, |_| {});
        trek.update(cx, |ws, cx| {
            ws.bot_send(&id, None, "mock:say Hello".into(), vec![], cx)
        });
        let thread = made(&trek, cx, &id).threads[0].clone();
        trek.wait_done(cx, &thread, trek_core::RunState::Idle).await;
        let said = trek.items(cx, &thread).len();
        // The bot is moved to an agent that isn't here.
        trek.update(cx, |ws, _| {
            let b = (ws.bots.bots.iter_mut()).find(|b| b.id == id).unwrap();
            b.trek.as_mut().unwrap().agent = Some(AgentId::ClaudeCode.key());
            ws.settings.disabled_agents = vec![AgentId::ClaudeCode.key()];
        });
        assert!(
            trek.read(cx, |ws, _| ws.bot_cant_take(&id, false))
                .is_some()
        );
        trek.update(cx, |ws, cx| {
            ws.bot_send(&id, None, "And now?".into(), vec![], cx)
        });
        assert_eq!(trek.items(cx, &thread).len(), said, "nothing went");
        let unsent = trek.read(cx, |ws, _| ws.bots.unsent.get(&id).cloned());
        assert_eq!(unsent.as_deref(), Some("And now?"));
        assert!(wrong(&trek, cx, &id).0.unwrap().contains("Claude Code"));
    });
}

#[test]
fn claude_code_named_for_want_of_any_agent_isnt_ready() {
    run(async |cx| {
        let trek = open(cx);
        let id = bot(&trek, cx, |t| {
            daily(t);
            t.agent = Some(AgentId::ClaudeCode.key());
        });
        trek.update(cx, |ws, _| {
            ws.agents.clear();
            ws.settings.disabled_agents = vec![mock().key(), AgentId::ClaudeCode.key()];
        });
        tick(&trek, cx);
        let t = made(&trek, cx, &id);
        assert!(
            t.threads.is_empty() && t.last_run.is_none(),
            "the run waits"
        );
        assert!(wrong(&trek, cx, &id).0.is_some());
    });
}

#[test]
fn a_run_due_as_trek_opens_waits_quietly_while_agents_are_looked_for() {
    run(async |cx| {
        let trek = open(cx);
        let id = bot(&trek, cx, daily);
        off(&trek, cx, true);
        trek.update(cx, |ws, _| (ws.detecting, ws.looked) = (true, false));
        tick(&trek, cx);
        assert!(made(&trek, cx, &id).threads.is_empty());
        assert_eq!(wrong(&trek, cx, &id), (None, 0));
        trek.update(cx, |ws, _| (ws.detecting, ws.looked) = (false, true));
        off(&trek, cx, false);
        tick(&trek, cx);
        assert_eq!(made(&trek, cx, &id).threads.len(), 1);
    });
}
