//! Grok Build, which Cursor was renamed to, is one agent to choose, whichever of its two CLIs is
//! here (`trek_core::grok_build`), and what was on Cursor's keeps working. The CLIs are made up
//! (`Workspace::pretend_grok_build`): none is run.

mod common;

use common::{Trek, open, run};
use gpui_kit::TestAppContext;
use trek_app::workspace::{Route, SettingsPage};
use trek_core::{AgentId, Effort, HandHolding};
use trek_remote as tr;

const NEW: &str = "acp:grok";
const OLD: &str = "acp:cursor";

fn found(trek: &Trek, cx: &mut TestAppContext, case: &str) {
    trek.update(cx, |ws, cx| ws.pretend_grok_build(case, cx))
        .unwrap();
    cx.run_until_parked();
    trek.render(cx);
}

fn ours(keys: impl IntoIterator<Item = AgentId>) -> Vec<String> {
    let mut keys: Vec<String> = (keys.into_iter())
        .filter(trek_core::grok_build::is)
        .map(|a| a.key())
        .collect();
    keys.sort();
    keys
}

/// The agents a phone is told of: Grok Build's, key and name.
fn on_a_phone(trek: &Trek, cx: &mut TestAppContext) -> Vec<(String, String)> {
    let (reply, mut answer) = tokio::sync::oneshot::channel();
    trek.update(cx, |ws, cx| {
        ws.remote_request(tr::HostRequest::Snapshot { reply }, cx)
    });
    cx.run_until_parked();
    let snapshot = answer.try_recv().expect("answered").expect("a snapshot");
    let mut agents: Vec<_> = (snapshot.agents.into_iter())
        .filter(|a| a.key == NEW || a.key == OLD)
        .map(|a| (a.key, a.name))
        .collect();
    agents.sort();
    agents
}

fn off(trek: &Trek, cx: &mut TestAppContext) -> Vec<String> {
    let mut off = trek.read(cx, |ws, _| ws.settings.disabled_agents.clone());
    off.sort();
    off
}

// One test: the names are the process's (`grok_build::note`).
#[test]
fn grok_build_is_one_agent_and_cursors_threads_stay() {
    run(async |cx| {
        let trek = open(cx);
        trek.update(cx, |ws, cx| {
            ws.navigate(Route::Settings(SettingsPage::Agents), cx)
        });
        let one = "Grok Build".to_string();
        let beside = "Grok Build (old Cursor app)".to_string();
        for (case, rows, runs) in [
            ("none", vec![NEW], vec![]),
            ("old", vec![OLD], vec![OLD]),
            ("new", vec![NEW], vec![OLD, NEW]),
            ("same", vec![NEW], vec![OLD, NEW]),
            ("both", vec![OLD, NEW], vec![OLD, NEW]),
        ] {
            found(&trek, cx, case);
            // Settings lists what's shown; an agent that isn't installed has its row there too.
            for key in [NEW, OLD] {
                let row = trek.visible(cx, format!("account-{key}"))
                    || trek.visible(cx, format!("install-{key}"));
                assert_eq!(row, rows.contains(&key), "{case}: {key}'s row in Settings");
            }
            // What's offered is what's shown and here; what runs may be more.
            let offered: Vec<&str> = rows.iter().copied().filter(|k| runs.contains(k)).collect();
            trek.read(cx, |ws, _| {
                assert_eq!(ours(ws.picker_agents()), offered, "{case}: the model menu");
                assert_eq!(ours(ws.offered_agents()), offered, "{case}");
                assert_eq!(ours(ws.usage_providers()), offered, "{case}: Usage");
                assert_eq!(ours(ws.ready_agents()), runs, "{case}: what can run");
                let asked = trek_app::composer::find_model(ws, "composer 2").map(|(a, _)| a);
                assert_eq!(asked.is_some(), !offered.is_empty(), "{case}");
                assert!(
                    asked.is_none_or(|a| offered.contains(&a.key().as_str())),
                    "{case}: a model by name is one on offer"
                );
            });
            let phone: Vec<String> = on_a_phone(&trek, cx).into_iter().map(|(k, _)| k).collect();
            assert_eq!(phone, offered, "{case}: a phone's list");
            // Told apart only where there are two.
            let old = if case == "both" { &beside } else { &one };
            assert_eq!(&AgentId::from_key(OLD).display_name(), old, "{case}");
            assert_eq!(AgentId::from_key(NEW).display_name(), one, "{case}");
        }

        // A thread from when it was Cursor, with the old CLI gone: it opens, its agent can run,
        // and a phone finds it, apart from the one to choose.
        found(&trek, cx, "new");
        let id = trek.update(cx, |ws, cx| {
            let t = (ws.store)
                .create_thread(
                    Some(&trek.project),
                    AgentId::from_key(OLD),
                    None,
                    Effort::Medium,
                    HandHolding::Auto,
                )
                .expect("thread");
            ws.reload(cx);
            ws.navigate(Route::Thread(t.id.clone()), cx);
            t.id
        });
        trek.render(cx);
        trek.read(cx, |ws, _| {
            let t = ws.thread(&id).expect("listed");
            assert_eq!(t.agent.key(), OLD, "its stored id stays");
            assert_eq!(t.agent.display_name(), one);
            assert!(ws.ready_agents().contains(&t.agent));
        });
        assert_eq!(
            on_a_phone(&trek, cx),
            [(OLD.to_string(), beside.clone()), (NEW.to_string(), one)]
        );

        // One program: an update of it waits for that thread's turn too, and its row isn't said
        // to be unchecked.
        assert!(!trek.read(cx, |ws, _| ws.agent_busy(NEW)));
        trek.update(cx, |ws, _| {
            let live = ws.live.entry(id.clone()).or_default();
            live.turn_started = Some(std::time::Instant::now());
        });
        assert!(trek.read(cx, |ws, _| ws.agent_busy(NEW)));
        found(&trek, cx, "both");
        assert!(!trek.read(cx, |ws, _| ws.agent_busy(NEW)), "two programs");
        assert!(trek.read(cx, |ws, _| ws.agent_busy(OLD)));
        found(&trek, cx, "new");

        // One switch, and a star given when it was Cursor's.
        trek.update(cx, |ws, _| ws.turn_agent(NEW, false));
        assert_eq!(off(&trek, cx), [OLD, NEW]);
        assert_eq!(ours(trek.read(cx, |ws, _| ws.ready_agents())), [""; 0]);
        trek.update(cx, |ws, _| ws.turn_agent(NEW, true));
        assert_eq!(off(&trek, cx), [""; 0]);
        trek.update(cx, |ws, _| {
            ws.settings.general.favorite_models = vec![format!("{OLD}/composer-2")];
            assert_eq!(ws.favorite_models(), [format!("{NEW}/composer-2")]);
            ws.star_model(format!("{NEW}/composer-2"));
            assert!(ws.settings.general.favorite_models.is_empty());
        });

        // Two programs that became one: Cursor's was on and in use, so it stays on.
        trek.update(cx, |ws, _| ws.settings.disabled_agents = vec![NEW.into()]);
        found(&trek, cx, "same");
        assert_eq!(off(&trek, cx), [""; 0]);
        // Cursor's was off and Grok's on: on, as the row that's shown was.
        trek.update(cx, |ws, _| ws.settings.disabled_agents = vec![OLD.into()]);
        found(&trek, cx, "same");
        assert_eq!(off(&trek, cx), [""; 0]);
        // Still two: each keeps its own.
        trek.update(cx, |ws, _| ws.settings.disabled_agents = vec![OLD.into()]);
        found(&trek, cx, "both");
        assert_eq!(off(&trek, cx), [OLD]);

        // One wording for the old one, wherever it's named, and in the user's language.
        let named = |trek: &Trek, cx: &mut TestAppContext| {
            let mut names = trek.read(cx, |ws, _| {
                let old = |a: &AgentId| a.key() == OLD;
                let row = ws.agents.iter().find(|a| old(&a.agent)).expect("found");
                vec![row.name.clone(), row.agent.display_name()]
            });
            names.extend(
                (on_a_phone(trek, cx).into_iter()).filter_map(|(k, n)| (k == OLD).then_some(n)),
            );
            names
        };
        trek.update(cx, |ws, _| ws.settings.disabled_agents.clear());
        assert_eq!(named(&trek, cx), vec![beside; 3]);
        trek_i18n::test::preview(true);
        trek_i18n::apply(Some("it"));
        trek.update(cx, |ws, _| ws.name_agents_again());
        assert_eq!(named(&trek, cx), ["Grok Build (vecchia app Cursor)"; 3]);
        trek_i18n::apply(Some("en"));
    });
}
